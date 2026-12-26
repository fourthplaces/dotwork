//! Live session History Mode, DAG Takes, `$0` Overlap Radar, Element Time Machine,
//! Contextual Blast-Radius Gate, and Isolated Impact Gallery operations on [`SessionStore`].
//!
//! Zero duplicate state: operates directly on `session.workspace.history()` (the single
//! canonical [`crate::history_engine::GraphHistoryStore`]).

use serde_json::{json, Value};

use crate::history_engine::{
    build_patch_tape, check_take_overlap, evaluate_blast_radius_gate,
    filter_beats_for_element_on_ref, prepare_composition, splice_element_time_machine_view, BeatKind,
    BeatNote, CommitCompatibility, DraftPick, HtmlCompileCache, RequestedScope, MAIN_REF,
};
use crate::history_targets::build_universal_impact_gallery_json;
use crate::workspace_reactors::WorkspaceChangeReason;
use crate::workspace_store::{WorkspaceReader, WorkspaceTransaction};

use super::helpers::session_engine_registry;
use super::SessionStore;

/// M30 (`P1-16`): Canonical review-guard key for a [`DraftPick`]. When `source_ref` is present,
/// includes `@<source_ref>` so multiple explicit picks sharing the same `beat_id` with distinct
/// Take-level side state (e.g. pending deletions) round-trip without clobbering each other!
pub(crate) fn pick_guard_key(pick: &DraftPick) -> String {
    match pick
        .source_ref
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        Some(src_ref) => format!("{}@{src_ref}", pick.beat_id),
        None => pick.beat_id.clone(),
    }
}

/// M29 (`P1-11`): Single fallible source-aware resolver shared by `history_prepare` and
/// `history_apply_with_guards` so Prepare and Apply strictly honor `pick.source_ref`, reject
/// ambiguous beat-only picks shared by multiple diverging Takes, and project identical pending
/// deletions, effective hashes, and restart-hydrated metadata conflicts!
fn resolve_pick_source_metadata(
    s: &super::Session,
    picks: &[crate::history_engine::DraftPick],
) -> Result<
    (
        std::collections::BTreeSet<String>,
        Vec<crate::history_engine::CompositionConflict>,
    ),
    String,
> {
    let mut pending_deletes = std::collections::BTreeSet::new();
    let mut hydrated_conflicts: Vec<crate::history_engine::CompositionConflict> = Vec::new();
    for pick in picks {
        let Some(beat) = s.workspace.history().get_beat(&pick.beat_id) else {
            continue;
        };
        let (_eff_hash, pending_for_pick, matched_refs) =
            effective_hash_pending_and_refs_for_pick(s, pick, &beat.tree_sha256)?;
        match &pick.scope {
            crate::history_engine::CommitScope::FullGraph => {
                for dp in pending_for_pick {
                    pending_deletes.insert(dp);
                }
                if matched_refs.is_empty() {
                    // M31 (`P0-03`): Historical beat with zero surviving Take ref tips MUST still
                    // consult durable beat-scoped hydrated metadata conflict provenance (stopping at
                    // any authoritative resolution snapshot) so generic FullGraph picks never drop
                    // unresolved conflicts!
                    for c in s.resolve_beat_hydrated_meta_conflicts(&pick.beat_id) {
                        if !hydrated_conflicts
                            .iter()
                            .any(|e| e.path == c.path && e.reason == c.reason)
                        {
                            hydrated_conflicts.push(c);
                        }
                    }
                } else {
                    for ref_name in &matched_refs {
                        if let Some(conflicts) = s.draft_hydrated_meta_conflicts.get(ref_name) {
                            for c in conflicts {
                                if !hydrated_conflicts
                                    .iter()
                                    .any(|e| e.path == c.path && e.reason == c.reason)
                                {
                                    hydrated_conflicts.push(c.clone());
                                }
                            }
                        }
                    }
                }
            }
            crate::history_engine::CommitScope::View { path, .. } => {
                let clean = path.trim().trim_start_matches('/');
                let alt = if clean.starts_with("pc/") {
                    clean.to_string()
                } else {
                    format!("pc/{clean}")
                };
                for dp in pending_for_pick {
                    if dp == clean || dp == alt {
                        pending_deletes.insert(dp);
                    }
                }
            }
            crate::history_engine::CommitScope::Element { .. } => {}
        }
    }
    Ok((pending_deletes, hydrated_conflicts))
}

impl SessionStore {
    /// Full DAG history state projected for the public/default reader (Contract 4.2, Surface #18).
    /// Excludes `ActorPrivate`, `SessionScoped`, and ownerless `SystemHidden` (`explore/*`) refs/beats,
    /// preserves Gate C1 compaction provenance split, and redacts Gate F2 `before` fields on public beats
    /// forked/promoted from private parents.
    pub fn history_beats(&self, session_id: &str) -> Result<Value, String> {
        let reader = self.public_reader_context(session_id)?;
        self.history_beats_for_reader(session_id, &reader)
    }

    /// Full DAG history state projected strictly for `reader` via [`crate::projection::SessionProjection`].
    pub fn history_beats_for_reader(
        &self,
        session_id: &str,
        reader: &dotwork_workspace_core::ReaderContext,
    ) -> Result<Value, String> {
        self.ensure_persisted_drafts_hydrated_for_ref(session_id, None)?;
        let guard = self.read_session(session_id)?;
        let s = &*guard;
        Ok(crate::projection::SessionProjection::new(s, reader).history_beats_json())
    }

    /// Read a historical asset directly from `beat_id`'s immutable `TreeView` (zero live bleed).
    pub fn history_asset_at_beat(
        &self,
        session_id: &str,
        beat_id: &str,
        key: &str,
    ) -> Result<Option<Vec<u8>>, String> {
        let reader = self.public_reader_context(session_id)?;
        self.history_asset_at_beat_for_reader(session_id, beat_id, key, &reader)
    }

    pub fn history_asset_at_beat_for_reader(
        &self,
        session_id: &str,
        beat_id: &str,
        key: &str,
        reader: &dotwork_workspace_core::ReaderContext,
    ) -> Result<Option<Vec<u8>>, String> {
        let guard = self.read_session(session_id)?;
        let s = &*guard;
        let proj = crate::projection::SessionProjection::new(s, reader);
        if proj.project_beat(beat_id).is_none() {
            return Err(format!("Unknown beat `{beat_id}`."));
        }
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
        let reader = self.public_reader_context(session_id)?;
        let code_files = {
            let guard = self.read_session(session_id)?;
            let s = &*guard;
            let h = s.workspace.history();
            let view = match beat_id.map(str::trim).filter(|b| !b.is_empty()) {
                Some(bid) => {
                    if crate::projection::SessionProjection::new(s, &reader)
                        .project_beat(bid)
                        .is_none()
                    {
                        return Err(format!("Unknown beat `{bid}`."));
                    }
                    h.project_beat(bid)
                        .ok_or_else(|| format!("Unknown beat `{bid}`."))?
                }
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
        let reader = self.public_reader_context(session_id)?;
        let engine_files = {
            let guard = self.read_session(session_id)?;
            let s = &*guard;
            let h = s.workspace.history();
            let view = match beat_id.map(str::trim).filter(|b| !b.is_empty()) {
                Some(bid) => {
                    if crate::projection::SessionProjection::new(s, &reader)
                        .project_beat(bid)
                        .is_none()
                    {
                        return Err(format!("Unknown beat `{bid}`."));
                    }
                    h.project_beat(bid)
                        .ok_or_else(|| format!("Unknown beat `{bid}`."))?
                }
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

    /// Content-addressed blob lookup across reader-authorized beats and Takes (Surface #19).
    /// Blobs reachable ONLY from private or hidden (`explore/*`) beats fail closed as `Ok(None)`.
    pub fn history_blob(&self, session_id: &str, sha256: &str) -> Result<Option<(Vec<u8>, String)>, String> {
        let reader = self.public_reader_context(session_id)?;
        self.history_blob_for_reader(session_id, sha256, &reader)
    }

    pub fn history_blob_for_reader(
        &self,
        session_id: &str,
        sha256: &str,
        reader: &dotwork_workspace_core::ReaderContext,
    ) -> Result<Option<(Vec<u8>, String)>, String> {
        self.ensure_persisted_drafts_hydrated_for_ref(session_id, None)?;
        let guard = self.read_session(session_id)?;
        let s = &*guard;
        let proj = crate::projection::SessionProjection::new(s, reader);
        if !proj.is_blob_authorized(sha256) {
            return Ok(None);
        }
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

    /// Build a client-local bidirectional [`crate::history_engine::PatchTapeWindow`] strictly over
    /// reader-authorized beats (Surface #18).
    pub fn history_patch_tape(
        &self,
        session_id: &str,
        canvas_path: &str,
        beat_ids: Option<Vec<String>>,
    ) -> Result<Value, String> {
        let reader = self.public_reader_context(session_id)?;
        self.history_patch_tape_for_reader(session_id, canvas_path, beat_ids, &reader)
    }

    pub fn history_patch_tape_for_reader(
        &self,
        session_id: &str,
        canvas_path: &str,
        beat_ids: Option<Vec<String>>,
        reader: &dotwork_workspace_core::ReaderContext,
    ) -> Result<Value, String> {
        self.ensure_persisted_drafts_hydrated_for_ref(session_id, None)?;
        // Snapshot the Arc-backed history DAG under the read lock, then drop the lock before
        // running multi-beat HTML compilation and diffing.
        let (history_snapshot, ids) = {
            let guard = self.read_session(session_id)?;
            let s = &*guard;
            let proj = crate::projection::SessionProjection::new(s, reader);
            let h = s.workspace.history();
            let ids: Vec<String> = match beat_ids {
                Some(requested) => requested
                    .into_iter()
                    .filter(|bid| proj.project_beat(bid).is_some())
                    .collect(),
                None => proj.authorized_beats().into_iter().map(|b| b.id).collect(),
            };
            (h.clone(), ids)
        };
        let blob_base = match self.http_base() {
            Some(base) => format!("{base}/api/dotwork/sessions/{session_id}/history/blobs"),
            None => format!("/api/dotwork/sessions/{session_id}/history/blobs"),
        };
        let mut cache = HtmlCompileCache::new().with_blob_base_url(blob_base);
        let tape = build_patch_tape(&history_snapshot, &mut cache, canvas_path, &ids)?;
        serde_json::to_value(&tape).map_err(|e| format!("Serialize patch tape: {e}"))
    }

    /// Filter beats to strictly those where `element_id`'s transitive dependency cone changed
    /// along `ref_name`'s DAG lineage (defaults to `"main"`).
    pub fn history_element_beats(
        &self,
        session_id: &str,
        file: &str,
        element_id: &str,
    ) -> Result<Value, String> {
        self.history_element_beats_on_ref(session_id, file, element_id, None)
    }

    /// Filter beats strictly along `ref_name`'s lineage (defaults to `"main"`), enforcing
    /// [`crate::projection::ReaderAuthorizedGraphView`] on both `ref_name` and returned beat IDs (P0-2).
    pub fn history_element_beats_on_ref(
        &self,
        session_id: &str,
        file: &str,
        element_id: &str,
        ref_name: Option<&str>,
    ) -> Result<Value, String> {
        let reader = self.public_reader_context(session_id)?;
        self.history_element_beats_on_ref_for_reader(session_id, file, element_id, ref_name, &reader)
    }

    pub fn history_element_beats_on_ref_for_reader(
        &self,
        session_id: &str,
        file: &str,
        element_id: &str,
        ref_name: Option<&str>,
        reader: &dotwork_workspace_core::ReaderContext,
    ) -> Result<Value, String> {
        self.ensure_persisted_drafts_hydrated_for_ref(session_id, ref_name)?;
        let (history_snapshot, authorized_ids) = {
            let guard = self.read_session(session_id)?;
            let s = &*guard;
            let gv = crate::projection::ReaderAuthorizedGraphView::new(
                s.workspace.history(),
                reader,
            );
            if let Some(rn) = ref_name.map(str::trim).filter(|r| !r.is_empty()) {
                gv.authorize_ref(rn)?;
            }
            let auth_ids: std::collections::HashSet<String> = gv
                .authorized_beats()
                .into_iter()
                .map(|b| b.id)
                .collect();
            (s.workspace.history().clone(), auth_ids)
        };
        let mut beats = filter_beats_for_element_on_ref(&history_snapshot, file, element_id, ref_name)?;
        beats.retain(|b| authorized_ids.contains(&b.beat_id));
        serde_json::to_value(&beats).map_err(|e| format!("Serialize element beats: {e}"))
    }

    /// Ephemeral `Fork` Element-Scoped Time Machine preview — strictly universal across all 3 engine
    /// execution classes with ZERO custom-engine boilerplate, enforcing beat authorization (P0-2):
    pub fn history_element_preview(
        &self,
        session_id: &str,
        beat_id: &str,
        file: &str,
        element_id: &str,
        canvas_path: Option<&str>,
    ) -> Result<Value, String> {
        let reader = self.public_reader_context(session_id)?;
        self.history_element_preview_for_reader(
            session_id,
            beat_id,
            file,
            element_id,
            canvas_path,
            &reader,
        )
    }

    pub fn history_element_preview_for_reader(
        &self,
        session_id: &str,
        beat_id: &str,
        file: &str,
        element_id: &str,
        canvas_path: Option<&str>,
        reader: &dotwork_workspace_core::ReaderContext,
    ) -> Result<Value, String> {
        let canvas = canvas_path.unwrap_or(file);
        let canvas_ws = if canvas.starts_with("pc/") {
            canvas.to_string()
        } else {
            format!("pc/{}", canvas.trim_start_matches('/'))
        };
        // Detach owned views & metadata under a short read lock, then drop the lock before compiling.
        let (
            live_owned,
            live_tree_sha256,
            base_beat_id,
            spliced_owned,
            target,
            is_streamed_native,
            project_root,
            project_fonts,
        ) = {
            let guard = self.read_session(session_id)?;
            let s = &*guard;
            let gv = crate::projection::ReaderAuthorizedGraphView::new(
                s.workspace.history(),
                reader,
            );
            if gv.project_beat(beat_id).is_none() {
                return Err(format!("Unknown beat `{beat_id}`."));
            }
            let h = s.workspace.history();
            let live_view = h.live_view();
            let target = live_view
                .read_text(&canvas_ws)
                .and_then(|src| paperclip::parse_document(&src, canvas).ok())
                .map(|doc| doc.effective_target().to_string())
                .unwrap_or_else(|| "html".to_string());

            let is_streamed_native = matches!(target.as_str(), "swiftui" | "compose")
                || live_view
                    .text_map_under("engines/")
                    .iter()
                    .any(|(path, content)| {
                        path.ends_with("/runner.json")
                            && serde_json::from_str::<Value>(content)
                                .ok()
                                .and_then(|v| {
                                    v.get("targetId")
                                        .and_then(Value::as_str)
                                        .map(|t| t == target)
                                })
                                .unwrap_or(false)
                    });

            let base_beat_id = h.live_beat_id().to_string();
            let live_tree_sha256 = h.live_tree_sha256().to_string();
            if is_streamed_native {
                (
                    live_view.to_owned_view(),
                    live_tree_sha256,
                    base_beat_id,
                    None,
                    target,
                    true,
                    s.project_root.clone(),
                    s.project_fonts.clone(),
                )
            } else {
                let spliced = splice_element_time_machine_view(h, beat_id, file, element_id, true)?;
                (
                    live_view.to_owned_view(),
                    live_tree_sha256,
                    base_beat_id,
                    Some(spliced.to_owned_view()),
                    target,
                    false,
                    s.project_root.clone(),
                    s.project_fonts.clone(),
                )
            }
        };

        if is_streamed_native {
            return Ok(json!({
                "mode": "nativeCrop",
                "targetId": target,
                "beatId": beat_id,
                "baseBeatId": base_beat_id,
                "file": file,
                "elementId": element_id,
                "canvasPath": canvas,
                "patches": [],
                "output": {
                    "historyElementCrop": {
                        "baseBeatId": base_beat_id,
                        "pastBeatId": beat_id,
                        "elementId": element_id,
                        "file": file,
                    }
                },
            }));
        }

        let spliced_owned = spliced_owned.expect("spliced view populated for non-native preview");
        let spliced_view = spliced_owned.as_tree_view();

        if target != "html" && target != "any" {
            let resolved_rel = canvas
                .trim_start_matches('/')
                .trim_start_matches("pc/")
                .to_string();
            let compiled = self.compile_history_tree_view(
                session_id,
                project_root.as_deref(),
                &project_fonts,
                &spliced_view,
                beat_id,
                &resolved_rel,
            )?;
            return Ok(json!({
                "mode": "payloadSplice",
                "targetId": target,
                "beatId": beat_id,
                "file": file,
                "elementId": element_id,
                "canvasPath": canvas,
                "patches": [],
                "output": compiled.get("payload").cloned().unwrap_or(Value::Null),
                "mountedArtifacts": compiled.get("mountedArtifacts").cloned().unwrap_or_else(|| json!({})),
            }));
        }

        let live_view = live_owned.as_tree_view();
        let blob_base = match self.http_base() {
            Some(base) => format!("{base}/api/dotwork/sessions/{session_id}/history/blobs"),
            None => format!("/api/dotwork/sessions/{session_id}/history/blobs"),
        };
        let mut cache = HtmlCompileCache::new().with_blob_base_url(blob_base);
        let head_out = cache.compile_tree(&live_view, &live_tree_sha256, canvas)?;
        let next_out = cache.compile_ephemeral(&spliced_view, canvas)?;
        let patches = paperclip_html::diff_html(&head_out, &next_out);
        Ok(json!({
            "mode": "htmlSplice",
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
        self.history_create_take_with_source_ref(session_id, ref_name, from_beat_id, None)
    }

    /// Fork a zero-copy isolated DAG Take (`ref_name`) from an explicit ref name (`from_ref_or_beat`)
    /// OR beat ID, resolving the exact source Take ref under the session write lock so baselines
    /// and requested scopes are inherited deterministically even when two Takes share a beat ID.
    pub fn history_create_take_with_source_ref(
        &self,
        session_id: &str,
        ref_name: &str,
        from_beat_id: Option<&str>,
        explicit_source_ref: Option<&str>,
    ) -> Result<Value, String> {
        let reader = self.public_reader_context(session_id)?;
        self.history_create_take_with_source_ref_for_reader(
            session_id,
            ref_name,
            from_beat_id,
            explicit_source_ref,
            &reader,
        )
    }

    pub fn history_create_take_with_source_ref_for_reader(
        &self,
        session_id: &str,
        ref_name: &str,
        from_beat_id: Option<&str>,
        explicit_source_ref: Option<&str>,
        reader: &dotwork_workspace_core::ReaderContext,
    ) -> Result<Value, String> {
        let ref_key = ref_name.trim();
        if ref_key.is_empty() || ref_key == MAIN_REF {
            return Err("Take `refName` must be a non-empty name other than `main`.".to_string());
        }
        if ref_key.starts_with("git/") {
            return Err(format!(
                "Ref `{ref_key}` is in the read-only `git/*` namespace; create a `take/...` ref instead."
            ));
        }
        let explicit_source_ref = match explicit_source_ref {
            Some(raw) => {
                let trimmed = raw.trim();
                if trimmed.is_empty() {
                    return Err(
                        "`fromRef` must not be blank; omit it to branch from `main`.".to_string()
                    );
                }
                Some(trimmed)
            }
            None => None,
        };
        let from_beat_id = match from_beat_id {
            Some(raw) => {
                let trimmed = raw.trim();
                if trimmed.is_empty() {
                    return Err(
                        "`fromBeatId` must not be blank; omit it to branch from `main`."
                            .to_string(),
                    );
                }
                Some(trimmed)
            }
            None => None,
        };
        let (rev, out, takes_payload) = {
            let mut guard = self.write_session(session_id)?;
            let s = &mut *guard;
            self.hydrate_persisted_live_draft_if_present(s, ref_key)?;
            if s.workspace.history().resolve_ref(ref_key).is_some() {
                return Err(format!("Take `{ref_key}` already exists."));
            }
            let prev_side_state = s.snapshot_take_side_state();

            let fork_reader = reader.clone();
            let resolve_raw_beat_source_take = |beat_id: &str| -> Result<Option<String>, String> {
                // When branching explicitly from `main`'s live beat ID, do NOT mistake sibling
                // empty Takes sitting on `main` for an ambiguous Take fork!
                if beat_id == s.workspace.history().live_beat_id() {
                    return Ok(None);
                }
                let gv = crate::projection::ReaderAuthorizedGraphView::new(
                    s.workspace.history(),
                    &fork_reader,
                );
                // P1-2: Only consider reader-authorized refs so hidden Take names NEVER leak!
                let matching: Vec<String> = gv
                    .authorized_refs()
                    .into_iter()
                    .filter(|(k, v)| k.as_str() != MAIN_REF && v.as_str() == beat_id)
                    .map(|(k, _)| k)
                    .collect();
                if matching.len() > 1 {
                    return Err(format!(
                        "Ambiguous fork source beat `{beat_id}` shared by multiple Takes ({}); pass an explicit `fromRef` ref name instead.",
                        matching.join(", ")
                    ));
                }
                Ok(matching.into_iter().next())
            };

            let (resolved_from_beat, source_take_ref): (Option<String>, Option<String>) =
                if let Some(raw_src) = explicit_source_ref {
                    let gv = crate::projection::ReaderAuthorizedGraphView::new(
                        s.workspace.history(),
                        &fork_reader,
                    );
                    if let Some(beat) = s.workspace.history().resolve_ref(raw_src).map(str::to_string)
                    {
                        // P1-2: Authorize source ref BEFORE allowing fork (prevents laundering `explore/*` or private Takes!).
                        gv.authorize_ref(raw_src)?;
                        let take_src = if raw_src != MAIN_REF {
                            Some(raw_src.to_string())
                        } else {
                            None
                        };
                        (Some(beat), take_src)
                    } else {
                        // Treat as raw beat ID if it does not match a ref name; authorize beat visibility!
                        if gv.project_beat(raw_src).is_none() {
                            return Err(format!(
                                "Cannot fork Take `{ref_key}` from unknown or unauthorized beat `{raw_src}`"
                            ));
                        }
                        let src_take = resolve_raw_beat_source_take(raw_src)?;
                        (Some(raw_src.to_string()), src_take)
                    }
                } else if let Some(fb) = from_beat_id {
                    let gv = crate::projection::ReaderAuthorizedGraphView::new(
                        s.workspace.history(),
                        &fork_reader,
                    );
                    if gv.project_beat(fb).is_none() {
                        return Err(format!(
                            "Cannot fork Take `{ref_key}` from unknown or unauthorized beat `{fb}`"
                        ));
                    }
                    let src_take = resolve_raw_beat_source_take(fb)?;
                    (Some(fb.to_string()), src_take)
                } else {
                    (None, None)
                };

            let base_beat = s
                .workspace
                .history_mut()
                .create_take(ref_key, resolved_from_beat.as_deref())?;
            // Resolve inherited baselines through ONE canonical ancestor-walking resolver so
            // forking from ANY historical (non-tip) Take beat preserves its disk-freshness guards!
            let mut inherited_baselines =
                super::live_draft::resolve_beat_disk_baselines(s, &base_beat);
            let mut inherited_conflicts: Vec<crate::history_engine::CompositionConflict> =
                Vec::new();
            if let Some(ref src_ref) = source_take_ref {
                if let Some(src_baselines) = s.draft_disk_baselines.get(src_ref) {
                    for (k, v) in src_baselines {
                        inherited_baselines.insert(k.clone(), v.clone());
                    }
                }
                if let Some(src_deletes) = s.draft_pending_deletes.get(src_ref).cloned() {
                    if !src_deletes.is_empty() {
                        s.draft_pending_deletes
                            .insert(ref_key.to_string(), src_deletes);
                    }
                }
                if let Some(src_scope) = s.draft_requested_scopes.get(src_ref).cloned() {
                    s.draft_requested_scopes
                        .insert(ref_key.to_string(), src_scope);
                }
                // M30 (`P0-01`): Atomically inherit unresolved restart metadata conflict provenance
                // from the source Take so forking a conflicted Take can NEVER clear its block!
                if let Some(src_conflicts) = s.draft_hydrated_meta_conflicts.get(src_ref) {
                    for c in src_conflicts {
                        if !inherited_conflicts
                            .iter()
                            .any(|e| e.path == c.path && e.reason == c.reason)
                        {
                            inherited_conflicts.push(c.clone());
                        }
                    }
                }
            } else {
                // Branching from a raw historical beat ID: inherit any conflict provenance along
                // its non-main Take ancestry (`P0-01`).
                inherited_conflicts = s.resolve_beat_hydrated_meta_conflicts(&base_beat);
            }
            if !inherited_conflicts.is_empty() {
                s.draft_hydrated_meta_conflicts
                    .insert(ref_key.to_string(), inherited_conflicts.clone());
                s.beat_hydrated_meta_conflicts
                    .insert(base_beat.clone(), inherited_conflicts);
            }
            if !inherited_baselines.is_empty() {
                s.draft_disk_baselines
                    .insert(ref_key.to_string(), inherited_baselines.clone());
                s.beat_disk_baselines
                    .insert(base_beat.clone(), inherited_baselines);
            }
            let persistence_warning = match self.persist_live_draft_store_full(s) {
                Ok(warn) => warn,
                Err(err) => {
                    s.restore_take_side_state(prev_side_state);
                    let _ = s.workspace.history_mut().delete_take(ref_key);
                    return Err(format!("Failed to persist take creation to disk: {err}"));
                }
            };
            s.bump_manifest_version();
            let pub_reader = dotwork_workspace_core::ReaderContext::public(
                self.authority_instance_id().to_string(),
                s.incarnation,
            );
            let (active_takes, refs) =
                crate::projection::SessionProjection::new(s, &pub_reader).active_takes_and_refs();
            let out = json!({
                "refName": ref_key,
                "beatId": base_beat,
                "refs": refs,
                "persistenceWarning": persistence_warning,
            });
            let ev_payload = json!({
                "refs": refs,
                "activeTakes": active_takes,
                "latestRef": ref_key,
            });
            (s.rev, out, ev_payload)
        };
        self.emit(session_id, "takes_updated", rev, takes_payload);
        Ok(out)
    }

    /// Dismiss an ephemeral DAG Take ref durably (persists deletion so discarded Takes never
    /// resurrect after server restart; never touches `"main"` or read-only `"git/*"` refs).
    pub fn history_delete_take(&self, session_id: &str, ref_name: &str) -> Result<Value, String> {
        let ref_key = ref_name.trim();
        if ref_key.is_empty() || ref_key == MAIN_REF {
            return Err("Take `refName` must be a non-empty name other than `main`.".to_string());
        }
        if ref_key.starts_with("git/") {
            return Err(format!(
                "Imported git branch ref `{ref_key}` is read-only and cannot be deleted."
            ));
        }
        let (rev, out, takes_payload, discarded_payload) = {
            let mut guard = self.write_session(session_id)?;
            let s = &mut *guard;
            self.hydrate_persisted_live_draft_if_present(s, ref_key)?;
            let prev_ref_head = s.workspace.history().resolve_ref(ref_key).map(str::to_string);
            let prev_side_state = s.snapshot_take_side_state();
            let discarded_paths: Vec<String> = {
                let h = s.workspace.history();
                if let Some(draft_view) = h.project_ref(ref_key) {
                    super::live_draft::diff_tree_paths(&h.live_view(), &draft_view)
                        .into_iter()
                        .filter_map(|v| v.get("path").and_then(Value::as_str).map(str::to_string))
                        .collect()
                } else {
                    Vec::new()
                }
            };
            let deleted = s.workspace.history_mut().delete_take(ref_key)?;
            // M30 (`P2-01`): Remove ALL ref-keyed side state (including `draft_hydrated_meta_conflicts`).
            s.remove_take_side_state(ref_key);
            let persistence_warning = match self.persist_live_draft_store_full(s) {
                Ok(warn) => warn,
                Err(err) => {
                    s.restore_take_side_state(prev_side_state);
                    if let Some(old_beat) = prev_ref_head {
                        let _ = s.workspace.history_mut().create_take(ref_key, Some(&old_beat));
                    }
                    return Err(format!("Failed to persist take deletion to disk: {err}"));
                }
            };
            s.bump_manifest_version();
            let pub_reader = dotwork_workspace_core::ReaderContext::public(
                self.authority_instance_id().to_string(),
                s.incarnation,
            );
            let (active_takes, refs) =
                crate::projection::SessionProjection::new(s, &pub_reader).active_takes_and_refs();
            let out = json!({
                "refName": ref_key,
                "deleted": deleted,
                "refs": refs,
                "persistenceWarning": persistence_warning,
            });
            let ev_payload = json!({
                "refs": refs,
                "activeTakes": active_takes,
            });
            // P1.11: Also emit `live_draft_discarded` so LiveOverlayController & LiveDesignBarApp
            // immediately invalidate when the active Take is deleted via the history endpoint!
            let discarded_payload = json!({
                "ok": true,
                "refName": ref_key,
                "deleted": deleted,
                "changedPaths": discarded_paths,
                "mainBeatId": s.workspace.history().live_beat_id(),
                "mainTreeSha256": s.workspace.history().live_tree_sha256(),
            });
            (s.rev, out, ev_payload, discarded_payload)
        };
        self.emit(session_id, "takes_updated", rev, takes_payload);
        self.emit(session_id, "live_draft_discarded", rev, discarded_payload);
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
        let ref_key = ref_name.trim();
        if ref_key.is_empty() || ref_key == MAIN_REF {
            return Err("Use standard workspace/tx or history/apply to mutate `main`.".to_string());
        }
        if ref_key.starts_with("git/") {
            return Err(format!(
                "Imported git branch ref `{ref_key}` is read-only; fork a new `take/...` ref first."
            ));
        }
        let label = tx.label.clone();
        let (rev, out, takes_payload, live_draft_payload) = {
            let mut guard = self.write_session(session_id)?;
            let s = &mut *guard;
            self.hydrate_persisted_live_draft_if_present(s, ref_key)?;
            let prev_baselines = s.draft_disk_baselines.clone();
            let mut touched_paths: Vec<String> = Vec::new();
            for op in &tx.ops {
                match op {
                    crate::workspace_store::DocOp::PutText { path, .. }
                    | crate::workspace_store::DocOp::PutBlob { path, .. }
                    | crate::workspace_store::DocOp::PatchText { path, .. }
                    | crate::workspace_store::DocOp::Delete { path } => {
                        touched_paths.push(path.clone());
                    }
                    crate::workspace_store::DocOp::Move { from, to } => {
                        touched_paths.push(from.clone());
                        touched_paths.push(to.clone());
                    }
                }
            }
            let take_abort_snap = s.workspace.history().take_abort_snapshot(ref_key);
            let prev_side_state = s.snapshot_take_side_state();
            let prev_take_meta = s
                .workspace
                .history()
                .project_ref(ref_key)
                .map(|v| v.tree_snapshot().meta.clone())
                .unwrap_or_else(|| s.workspace.meta().clone());
            let current_main_meta = s.workspace.meta().clone();
            let resolved_conflict_paths: Option<std::collections::BTreeSet<String>> =
                tx.next_meta.as_ref().map(|next_meta| {
                    let changed_vs_take =
                        crate::history_engine::compose::collect_meta_changed_field_paths(
                            &prev_take_meta,
                            next_meta,
                        );
                    if !changed_vs_take.is_empty() {
                        changed_vs_take.into_iter().collect()
                    } else if tx.ops.is_empty() {
                        // Explicit metadata-only resolution confirming the Take's chosen values
                        // (including M34 `P1-04`: when a conflicted Take has converged to match
                        // `main` identically, confirming that identical metadata resolves all
                        // existing hydrated metadata conflicts on `ref_key`!).
                        let changed_vs_main =
                            crate::history_engine::compose::collect_meta_changed_field_paths(
                                &current_main_meta,
                                next_meta,
                            );
                        if !changed_vs_main.is_empty() {
                            changed_vs_main.into_iter().collect()
                        } else {
                            s.draft_hydrated_meta_conflicts
                                .get(ref_key)
                                .map(|list| list.iter().map(|c| c.path.clone()).collect())
                                .unwrap_or_default()
                        }
                    } else {
                        std::collections::BTreeSet::new()
                    }
                });
            super::live_draft::record_take_first_touch_baselines(s, ref_key, &touched_paths, None)?;
            // P0-2: Reconcile `draft_pending_deletes` on generic Take writes so a subsequent
            // PutText/PutBlob/PatchText/Move destination resolves any stale pending deletion!
            super::live_draft::reconcile_take_pending_deletes_after_ops(s, ref_key, &tx.ops);
            let kind = if tx.by == "ai" {
                BeatKind::AiTurn
            } else {
                BeatKind::Edit
            };
            s.workspace.history_mut().begin_deferred_compaction();
            let tx_author_copy = tx.author.clone();
            let tx_label_copy = tx.label.clone();
            let mut outcome = match s.workspace.history_mut().commit_tx_on(
                ref_key,
                tx,
                kind,
                true,
                None,
                Vec::new(),
                external_ref,
            ) {
                Ok(out) => out,
                Err(err) => {
                    s.restore_take_side_state(prev_side_state);
                    s.draft_disk_baselines = prev_baselines;
                    s.workspace
                        .history_mut()
                        .rollback_failed_take_commit(take_abort_snap);
                    return Err(err);
                }
            };
            // M29 (`P0-05`) + M31/M32 (`P1-02`): Clear ONLY hydrated metadata conflicts whose
            // specific field paths were explicitly resolved by `tx.next_meta`, AND record the
            // authoritative post-resolution conflict snapshot (including `vec![]` when all conflicts
            // were cleared) on a real beat — minting a dedicated resolution beat even when the user
            // confirmed the Take's existing value (`outcome.beat_id == None`)!
            let mut recorded_resolution = false;
            if let Some(ref resolved_paths) = resolved_conflict_paths {
                if !resolved_paths.is_empty() {
                    if let Some(list) = s.draft_hydrated_meta_conflicts.get_mut(ref_key) {
                        let before_len = list.len();
                        list.retain(|c| !resolved_paths.contains(&c.path));
                        if list.len() != before_len {
                            recorded_resolution = true;
                        }
                        if list.is_empty() {
                            s.draft_hydrated_meta_conflicts.remove(ref_key);
                        }
                    }
                }
            }
            if recorded_resolution && outcome.beat_id.is_none() {
                match s.workspace.history_mut().record_metadata_resolution_beat_on(
                    ref_key,
                    &tx_author_copy,
                    &tx_label_copy,
                ) {
                    Ok(res_out) => outcome = res_out,
                    Err(err) => {
                        s.restore_take_side_state(prev_side_state);
                        s.draft_disk_baselines = prev_baselines;
                        s.workspace
                            .history_mut()
                            .rollback_failed_take_commit(take_abort_snap);
                        return Err(err);
                    }
                }
            }
            if let Some(ref bid) = outcome.beat_id {
                if let Some(map) = s.draft_disk_baselines.get(ref_key).cloned() {
                    s.beat_disk_baselines.insert(bid.clone(), map);
                }
                if recorded_resolution {
                    let remaining = s
                        .draft_hydrated_meta_conflicts
                        .get(ref_key)
                        .cloned()
                        .unwrap_or_default();
                    s.beat_hydrated_meta_conflicts.insert(bid.clone(), remaining);
                }
            }
            let persistence_warning = match self.persist_live_draft_store_if_disk_backed(s) {
                Ok(warn) => warn,
                Err(err) => {
                    s.restore_take_side_state(prev_side_state);
                    s.draft_disk_baselines = prev_baselines;
                    s.workspace
                        .history_mut()
                        .rollback_failed_take_commit(take_abort_snap);
                    return Err(format!("Failed to persist take commit to disk: {err}"));
                }
            };
            s.maybe_auto_compact_and_prune();
            s.bump_manifest_version();
            let pub_reader = dotwork_workspace_core::ReaderContext::public(
                self.authority_instance_id().to_string(),
                s.incarnation,
            );
            let (active_takes, refs) =
                crate::projection::SessionProjection::new(s, &pub_reader).active_takes_and_refs();
            let effective_tree_sha =
                super::live_draft::effective_ref_revision_hash(s, ref_key, &outcome.tree_sha256);
            let out = json!({
                "refName": ref_key,
                "beatId": outcome.beat_id,
                "treeSha256": effective_tree_sha,
                "effectiveTreeSha256": effective_tree_sha,
                "rawTreeSha256": outcome.tree_sha256,
                "changedPaths": outcome.changed_paths,
                "mutated": outcome.mutated,
                "persistenceWarning": persistence_warning,
            });
            let ev_payload = json!({
                "refs": refs,
                "activeTakes": active_takes,
                "latestRef": ref_key,
                "latestLabel": label,
            });
            // P1-10 + P1.14: Also emit `live_draft_updated` with the canonical effective revision
            // hash so `LiveOverlayController` and `LiveDesignBarApp` stay in lockstep!
            let live_draft_payload = json!({
                "refName": ref_key,
                "beatId": outcome.beat_id,
                "treeSha256": effective_tree_sha,
                "changedPaths": outcome.changed_paths,
                "label": label,
            });
            (s.rev, out, ev_payload, live_draft_payload)
        };
        self.emit(session_id, "takes_updated", rev, takes_payload);
        self.emit(session_id, "live_draft_updated", rev, live_draft_payload);
        Ok(out)
    }

    /// M35 (`P1-06`): Explicit, transport-accessible Take metadata-conflict confirmation.
    /// Verifies Take identity (`expected_beat_id` / `expected_tree_sha256`), authorizes every
    /// confirmed metadata field path against active `FieldLock`s and leases for `author`, clears
    /// the resolved conflicts, mints an immutable zero-diff resolution tombstone beat on `ref_name`,
    /// and persists to CAS atomically (rolling back cleanly on persistence failure).
    #[allow(clippy::too_many_arguments)]
    pub fn history_confirm_take_metadata(
        &self,
        session_id: &str,
        ref_name: &str,
        author: &str,
        label: Option<&str>,
        expected_beat_id: Option<&str>,
        expected_tree_sha256: Option<&str>,
        resolve_paths: Option<&[String]>,
    ) -> Result<Value, String> {
        let ref_key = ref_name.trim();
        if ref_key.is_empty() || ref_key == MAIN_REF || ref_key.starts_with("git/") {
            return Err(format!(
                "Cannot confirm Take metadata on invalid or read-only ref `{ref_name}`."
            ));
        }
        let clean_label = label
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("Confirm Take metadata resolution")
            .to_string();
        let now_ms = super::now_epoch_ms();
        let (rev, out, takes_payload, live_draft_payload) = {
            let mut guard = self.write_session(session_id)?;
            let s = &mut *guard;
            self.hydrate_persisted_live_draft_if_present(s, ref_key)?;
            let draft_beat = s
                .workspace
                .history()
                .resolve_ref(ref_key)
                .map(str::to_string)
                .ok_or_else(|| format!("Unknown Take ref `{ref_key}`."))?;
            let raw_tree_sha = s
                .workspace
                .history()
                .project_ref(ref_key)
                .map(|v| v.tree_snapshot().compute_hash())
                .ok_or_else(|| format!("Failed to project Take `{ref_key}`."))?;
            let effective_tree_sha =
                super::live_draft::effective_ref_revision_hash(s, ref_key, &raw_tree_sha);
            if let Some(raw_exp_bid) = expected_beat_id {
                let exp_bid = raw_exp_bid.trim();
                if exp_bid.is_empty() {
                    return Err("`expectedBeatId` must not be blank when supplied.".to_string());
                }
                if exp_bid != draft_beat {
                    return Err(format!(
                        "Take `{ref_key}` moved to beat `{draft_beat}` (expected `{exp_bid}`)."
                    ));
                }
            }
            if let Some(raw_exp_tree) = expected_tree_sha256 {
                let exp_tree = raw_exp_tree.trim();
                if exp_tree.is_empty() {
                    return Err(
                        "`expectedTreeSha256` must not be blank when supplied.".to_string()
                    );
                }
                // M35 (`P1-07`): Match EXCLUSIVELY against the effective review hash (matching
                // Manifest + Prepare + Keep) so raw tree hashes cannot bypass pending-delete checks!
                if exp_tree != effective_tree_sha {
                    return Err(format!(
                        "Take `{ref_key}` tree changed to `{effective_tree_sha}` (expected `{exp_tree}`)."
                    ));
                }
            }
            let unresolved = super::live_draft::collect_effective_take_unresolved_conflicts(
                s,
                ref_key,
                &draft_beat,
            );
            if unresolved.is_empty() {
                return Err(format!(
                    "Take `{ref_key}` has no unresolved hydrated metadata conflicts to confirm."
                ));
            }
            let target_paths: std::collections::BTreeSet<String> = match resolve_paths {
                Some(list) => {
                    if list.is_empty() {
                        return Err(
                            "`resolvePaths` must not be empty when provided.".to_string(),
                        );
                    }
                    let requested: std::collections::BTreeSet<String> = list
                        .iter()
                        .map(|p| p.trim().to_string())
                        .filter(|p| !p.is_empty())
                        .collect();
                    let matched: std::collections::BTreeSet<String> = unresolved
                        .iter()
                        .filter(|c| requested.contains(&c.path))
                        .map(|c| c.path.clone())
                        .collect();
                    if matched.is_empty() {
                        return Err(format!(
                            "None of the requested `resolvePaths` match unresolved conflicts on `{ref_key}`."
                        ));
                    }
                    matched
                }
                None => unresolved.iter().map(|c| c.path.clone()).collect(),
            };
            // Authorize EVERY confirmed metadata field path against active locks & leases!
            let target_fps: Vec<crate::reconciler::FieldPath> = target_paths
                .iter()
                .map(|p| crate::reconciler::FieldPath::parse(p))
                .collect();
            if let Err(conflicts) = s.reconciler.check_locks_and_leases_for_paths(
                &crate::reconciler::Actor::from_origin(author),
                None,
                &target_fps,
                now_ms,
            ) {
                let paths: Vec<&str> = conflicts.iter().map(|c| c.path.as_str()).collect();
                return Err(format!(
                    "Blocked by lock or lease on metadata path(s): {}",
                    paths.join(", ")
                ));
            }

            let take_abort_snap = s.workspace.history().take_abort_snapshot(ref_key);
            let prev_side_state = s.snapshot_take_side_state();
            let remaining: Vec<crate::history_engine::CompositionConflict> = unresolved
                .into_iter()
                .filter(|c| !target_paths.contains(&c.path))
                .collect();
            s.workspace.history_mut().begin_deferred_compaction();
            let outcome = match s.workspace.history_mut().record_metadata_resolution_beat_on(
                ref_key,
                author,
                &clean_label,
            ) {
                Ok(out) => out,
                Err(err) => {
                    s.restore_take_side_state(prev_side_state);
                    s.workspace
                        .history_mut()
                        .rollback_failed_take_commit(take_abort_snap);
                    return Err(err);
                }
            };
            if remaining.is_empty() {
                s.draft_hydrated_meta_conflicts.remove(ref_key);
            } else {
                s.draft_hydrated_meta_conflicts
                    .insert(ref_key.to_string(), remaining.clone());
            }
            if let Some(ref bid) = outcome.beat_id {
                if let Some(map) = s.draft_disk_baselines.get(ref_key).cloned() {
                    s.beat_disk_baselines.insert(bid.clone(), map);
                }
                s.beat_hydrated_meta_conflicts
                    .insert(bid.clone(), remaining.clone());
            }
            let persistence_warning = match self.persist_live_draft_store_if_disk_backed(s) {
                Ok(warn) => warn,
                Err(err) => {
                    s.restore_take_side_state(prev_side_state);
                    s.workspace
                        .history_mut()
                        .rollback_failed_take_commit(take_abort_snap);
                    return Err(format!(
                        "Failed to persist Take metadata confirmation to disk: {err}"
                    ));
                }
            };
            s.maybe_auto_compact_and_prune();
            s.bump_manifest_version();
            let pub_reader = dotwork_workspace_core::ReaderContext::public(
                self.authority_instance_id().to_string(),
                s.incarnation,
            );
            let (active_takes, refs) =
                crate::projection::SessionProjection::new(s, &pub_reader).active_takes_and_refs();
            let next_effective_sha =
                super::live_draft::effective_ref_revision_hash(s, ref_key, &outcome.tree_sha256);
            let resolved_vec: Vec<String> = target_paths.into_iter().collect();
            let out = json!({
                "refName": ref_key,
                "beatId": outcome.beat_id,
                "treeSha256": next_effective_sha,
                "effectiveTreeSha256": next_effective_sha,
                "rawTreeSha256": outcome.tree_sha256,
                "resolvedPaths": resolved_vec,
                "remainingConflictCount": remaining.len(),
                "changedPaths": Vec::<String>::new(),
                "mutated": true,
                "persistenceWarning": persistence_warning,
            });
            let ev_payload = json!({
                "refs": refs,
                "activeTakes": active_takes,
                "latestRef": ref_key,
                "latestLabel": clean_label,
            });
            let draft_ev_payload = json!({
                "refName": ref_key,
                "beatId": outcome.beat_id,
                "treeSha256": next_effective_sha,
                "changedPaths": Vec::<String>::new(),
                "label": clean_label,
            });
            (s.rev, out, ev_payload, draft_ev_payload)
        };
        self.emit(session_id, "takes_updated", rev, takes_payload);
        self.emit(session_id, "live_draft_updated", rev, live_draft_payload);
        Ok(out)
    }

    /// `$0` mechanical transitive blast-radius intersection between two parallel Takes!
    pub fn history_check_take_overlap(
        &self,
        session_id: &str,
        ref_a: &str,
        ref_b: &str,
    ) -> Result<Value, String> {
        let needs_hydrate = {
            let guard = self.read_session(session_id)?;
            !guard.persisted_drafts_hydrated
        };
        if needs_hydrate {
            let mut guard = self.write_session(session_id)?;
            self.hydrate_persisted_live_draft_if_present(&mut guard, ref_a)?;
        }
        let guard = self.read_session(session_id)?;
        let s = &*guard;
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
        let tgt = match target_ref {
            None => MAIN_REF,
            Some(raw) => {
                let trimmed = raw.trim();
                if trimmed.is_empty() {
                    return Err("`targetRef` must not be empty or whitespace.".to_string());
                }
                trimmed
            }
        };
        let needs_hydrate = {
            let guard = self.read_session(session_id)?;
            !guard.persisted_drafts_hydrated
        };
        if needs_hydrate {
            let mut guard = self.write_session(session_id)?;
            self.hydrate_persisted_live_draft_if_present(&mut guard, tgt)?;
        }
        let guard = self.read_session(session_id)?;
        let s = &*guard;
        let h = s.workspace.history();
        let locked_paths = s
            .reconciler
            .blocking_paths_readonly(None, crate::observe::now_epoch_ms());
        let mut prepared = prepare_composition(h, tgt, picks, &locked_paths, None)?;
        let (pick_pending_deletes, hydrated_conflicts) = resolve_pick_source_metadata(s, picks)?;
        if !pick_pending_deletes.is_empty() {
            let pending_vec: Vec<String> = pick_pending_deletes.iter().cloned().collect();
            for dp in &pending_vec {
                if !prepared.changed_paths.contains(dp) {
                    prepared.changed_paths.push(dp.clone());
                }
                if !prepared.affected_files.contains(dp) {
                    prepared.affected_files.push(dp.clone());
                }
            }
            let del_locks = crate::history_engine::compose::find_locked_path_conflicts(
                &pending_vec,
                &locked_paths,
            );
            for lp in del_locks {
                if !prepared.locked_conflicts.contains(&lp) {
                    prepared.locked_conflicts.push(lp);
                }
            }
            if !prepared.locked_conflicts.is_empty() {
                prepared.compatibility = CommitCompatibility::BlockedByLock;
            }
        }
        if !hydrated_conflicts.is_empty() {
            for c in hydrated_conflicts {
                if !prepared.composition_conflicts.iter().any(|e| e.path == c.path && e.reason == c.reason) {
                    prepared.composition_conflicts.push(c);
                }
            }
            if !matches!(prepared.compatibility, CommitCompatibility::BlockedByLock) {
                prepared.compatibility = CommitCompatibility::HasConflicts;
            }
        }
        let gate_verdict = requested_scope.map(|req| evaluate_blast_radius_gate(h, &prepared, req));

        let gallery_cards: Vec<Value> = if include_html_gallery {
            build_universal_impact_gallery_json(h, &prepared)
        } else {
            Vec::new()
        };

        // M26 (`P1-9`): For `main`, ALWAYS compute the raw target hash from `live_tree_sha256()`
        // (not the historical beat's `tree_sha256`), because post-Undo `main` preserves
        // `ImmutableSource` overlays absent from the older beat!
        let target_raw_tree_sha = if tgt == MAIN_REF {
            Some(h.live_tree_sha256().to_string())
        } else {
            h.resolve_ref(tgt)
                .and_then(|bid| h.get_beat(bid))
                .map(|b| b.tree_sha256.clone())
        };
        let target_effective_tree_sha = target_raw_tree_sha
            .as_deref()
            .map(|raw| super::live_draft::effective_ref_revision_hash(s, tgt, raw));
        let mut pick_trees: std::collections::BTreeMap<String, String> =
            std::collections::BTreeMap::new();
        let mut pick_raw_trees: std::collections::BTreeMap<String, String> =
            std::collections::BTreeMap::new();
        let mut pick_guards: Vec<Value> = Vec::with_capacity(picks.len());
        let mut beat_eff_sets: std::collections::BTreeMap<
            String,
            std::collections::BTreeSet<String>,
        > = std::collections::BTreeMap::new();
        let mut computed_picks: Vec<(usize, &DraftPick, String, String)> =
            Vec::with_capacity(picks.len());
        for (idx, pick) in picks.iter().enumerate() {
            if let Some(beat) = h.get_beat(&pick.beat_id) {
                let eff = effective_hash_for_pick(s, pick, &beat.tree_sha256)?;
                beat_eff_sets
                    .entry(pick.beat_id.clone())
                    .or_default()
                    .insert(eff.clone());
                computed_picks.push((idx, pick, beat.tree_sha256.clone(), eff));
            }
        }
        for (idx, pick, raw_sha, eff) in computed_picks {
            let guard_key = pick_guard_key(pick);
            pick_raw_trees.insert(pick.beat_id.clone(), raw_sha.clone());
            pick_trees.insert(guard_key.clone(), eff.clone());
            // Keep backward-compatible bare `beat_id` key ONLY when unambiguous across picks
            // (`P1-16`: two explicit `sourceRef` picks sharing one `beat_id` with different
            // effective hashes MUST NOT clobber each other in `pickTrees`!).
            if beat_eff_sets
                .get(&pick.beat_id)
                .is_some_and(|set| set.len() == 1)
            {
                pick_trees.insert(pick.beat_id.clone(), eff.clone());
            }
            pick_guards.push(json!({
                "index": idx,
                "beatId": pick.beat_id,
                "sourceRef": pick.source_ref,
                "guardKey": guard_key,
                "effectiveTreeSha256": eff,
                "rawTreeSha256": raw_sha,
            }));
        }

        Ok(json!({
            "beatId": prepared.beat_id,
            "targetRef": prepared.target_ref,
            "targetTreeSha256": target_effective_tree_sha,
            "targetEffectiveTreeSha256": target_effective_tree_sha,
            "targetRawTreeSha256": target_raw_tree_sha,
            "pickTrees": pick_trees,
            "pickRawTrees": pick_raw_trees,
            "pickGuards": pick_guards,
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
        self.history_apply_with_guards(
            session_id,
            target_ref,
            picks,
            author,
            label,
            allow_warnings,
            false,
            None,
            None,
        )
    }

    /// Guarded Phase 2 of Two-Phase Commit with explicit `allow_disk_overwrite` and optional
    /// content-addressed `expected_pick_trees` + `expected_target_tree_sha256` review identity
    /// binding (survives process restart where sequential beat IDs reset!).
    #[allow(clippy::too_many_arguments)]
    pub fn history_apply_with_guards(
        &self,
        session_id: &str,
        target_ref: Option<&str>,
        picks: &[DraftPick],
        author: &str,
        label: &str,
        allow_warnings: bool,
        allow_disk_overwrite: bool,
        expected_pick_trees: Option<&std::collections::BTreeMap<String, String>>,
        expected_target_tree_sha256: Option<&str>,
    ) -> Result<Value, String> {
        let tgt = target_ref.unwrap_or(MAIN_REF).trim();
        if tgt == MAIN_REF {
            return crate::mutation::execute_keep_take(
                self,
                session_id,
                crate::mutation::KeepTakePlan::HistoryApplyMain {
                    picks,
                    author,
                    label,
                    allow_warnings,
                    allow_disk_overwrite,
                    expected_pick_trees,
                    expected_target_tree_sha256,
                },
            );
        }
        self.history_apply_with_guards_inner(
            session_id,
            target_ref,
            picks,
            author,
            label,
            allow_warnings,
            allow_disk_overwrite,
            expected_pick_trees,
            expected_target_tree_sha256,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn history_apply_with_guards_inner(
        &self,
        session_id: &str,
        target_ref: Option<&str>,
        picks: &[DraftPick],
        author: &str,
        label: &str,
        allow_warnings: bool,
        allow_disk_overwrite: bool,
        expected_pick_trees: Option<&std::collections::BTreeMap<String, String>>,
        expected_target_tree_sha256: Option<&str>,
    ) -> Result<Value, String> {
        let tgt = target_ref.unwrap_or(MAIN_REF).trim();
        if tgt.is_empty() {
            return Err("`targetRef` must not be empty or whitespace.".to_string());
        }
        if tgt.starts_with("git/") {
            return Err(format!(
                "Imported git branch ref `{tgt}` is read-only; fork a new `take/...` ref first."
            ));
        }
        if let Some(raw_tgt_tree) = expected_target_tree_sha256 {
            if raw_tgt_tree.trim().is_empty() {
                return Err("`expectedTargetTreeSha256` must not be blank.".to_string());
            }
        }
        if let Some(pick_trees) = expected_pick_trees {
            for (bid, sha) in pick_trees {
                if sha.trim().is_empty() {
                    return Err(format!(
                        "`expectedTreeSha256` for pick `{bid}` must not be blank."
                    ));
                }
            }
        }
        let (rev, outcome_json, events, restored_payload, live_draft_payload, snap) = {
            let mut guard = self.write_session(session_id)?;
            let s = &mut *guard;
            self.hydrate_persisted_live_draft_if_present(s, tgt)?;

            // Hold the project-level OS persistence lock across `main` freshness checks & disk
            // publication so concurrent sessions cannot race this write!
            let held_persist_lock = if tgt == MAIN_REF {
                if let Some(root) = s.draft_persist_anchor().map(std::path::Path::to_path_buf) {
                    let dir = super::live_draft::live_draft_persist_dir(&root);
                    let lock = crate::history_engine::persist::acquire_persist_lock(&dir)?;
                    Some((dir, lock))
                } else {
                    None
                }
            } else {
                None
            };

            if let Some(raw_tgt_tree) = expected_target_tree_sha256 {
                let want = raw_tgt_tree.trim();
                // M26 (`P1-9`): Match `history_prepare` by reading `live_tree_sha256()` for `main`.
                let current_raw = if tgt == MAIN_REF {
                    Some(s.workspace.history().live_tree_sha256())
                } else {
                    s.workspace
                        .history()
                        .resolve_ref(tgt)
                        .and_then(|bid| s.workspace.history().get_beat(bid))
                        .map(|b| b.tree_sha256.as_str())
                };
                let current_effective = current_raw
                    .map(|raw| super::live_draft::effective_ref_revision_hash(s, tgt, raw));
                if current_effective.as_deref() != Some(want) {
                    let want_short: String = want.chars().take(12).collect();
                    let cur_short: String = current_effective
                        .as_deref()
                        .map(|h| h.chars().take(12).collect())
                        .unwrap_or_else(|| "none".to_string());
                    return Err(format!(
                        "Target ref `{tgt}` changed since prepare (expected effective tree `{want_short}`, found `{cur_short}`). Please review again before applying."
                    ));
                }
            }
            // M27 (`P1-13`): ALWAYS validate every pick's `source_ref` / pending-deletion
            // resolution even when `expected_pick_trees` is omitted, and collect any explicit
            // disk-only pending deletions carried by FullGraph / matching View picks!
            let mut pick_pending_deletes: std::collections::BTreeSet<String> =
                std::collections::BTreeSet::new();
            for pick in picks {
                let guard_key = pick_guard_key(pick);
                let expected_for_pick = expected_pick_trees.and_then(|pick_trees| {
                    pick_trees
                        .get(&guard_key)
                        .or_else(|| pick_trees.get(&pick.beat_id))
                });
                let Some(b) = s.workspace.history().get_beat(&pick.beat_id) else {
                    if let Some(want_raw) = expected_for_pick {
                        let want_short: String = want_raw.trim().chars().take(12).collect();
                        return Err(format!(
                            "Pick beat `{}` contents changed since prepare (expected effective tree `{want_short}`, found `none`). Please review again before applying.",
                            guard_key
                        ));
                    }
                    continue;
                };
                let (actual_eff, pending_for_pick) =
                    effective_hash_and_pending_deletes_for_pick(s, pick, &b.tree_sha256)?;
                if expected_pick_trees.is_some() {
                    let Some(want_raw) = expected_for_pick else {
                        return Err(format!(
                            "Incomplete `expectedPickTrees`: missing expected tree hash for pick `{}`.",
                            guard_key
                        ));
                    };
                    let want = want_raw.trim();
                    if actual_eff != want {
                        let want_short: String = want.chars().take(12).collect();
                        let act_short: String = actual_eff.chars().take(12).collect();
                        return Err(format!(
                            "Pick beat `{}` contents changed since prepare (expected effective tree `{want_short}`, found `{act_short}`). Please review again before applying.",
                            guard_key
                        ));
                    }
                }
                match &pick.scope {
                    crate::history_engine::CommitScope::FullGraph => {
                        for dp in pending_for_pick {
                            pick_pending_deletes.insert(dp);
                        }
                    }
                    crate::history_engine::CommitScope::View { path, .. } => {
                        let clean = path.trim().trim_start_matches('/');
                        let alt = if clean.starts_with("pc/") {
                            clean.to_string()
                        } else {
                            format!("pc/{clean}")
                        };
                        for dp in pending_for_pick {
                            if dp == clean || dp == alt {
                                pick_pending_deletes.insert(dp);
                            }
                        }
                    }
                    crate::history_engine::CommitScope::Element { .. } => {}
                }
            }

            let locked_paths = s
                .reconciler
                .blocking_paths_for_actor(Some(author), crate::observe::now_epoch_ms());
            let mut prepared =
                prepare_composition(s.workspace.history(), tgt, picks, &locked_paths, None)?;
            let (_resolved_deletes, hydrated_conflicts) = resolve_pick_source_metadata(s, picks)?;
            if !hydrated_conflicts.is_empty() {
                for c in hydrated_conflicts {
                    if !prepared.composition_conflicts.iter().any(|e| e.path == c.path && e.reason == c.reason) {
                        prepared.composition_conflicts.push(c);
                    }
                }
                if !matches!(prepared.compatibility, CommitCompatibility::BlockedByLock) {
                    prepared.compatibility = CommitCompatibility::HasConflicts;
                }
            }
            if !pick_pending_deletes.is_empty() {
                let locked_del_conflicts: Vec<String> = pick_pending_deletes
                    .iter()
                    .filter(|dp| {
                        let fp = crate::reconciler::FieldPath::from_workspace_path(dp);
                        locked_paths.iter().any(|lp| lp.conflicts_with(&fp))
                    })
                    .cloned()
                    .collect();
                if !locked_del_conflicts.is_empty() {
                    return Err(format!(
                        "Blocked by active FieldLock(s): {}",
                        locked_del_conflicts.join(", ")
                    ));
                }
            }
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

            if tgt == MAIN_REF && s.is_archive_session() {
                return Err(
                    "Cannot apply directly to `main` on a packed archive (.dotproj/.dotwork); export/save the archive project instead."
                        .to_string(),
                );
            }
            let allowed_roots = self.allowed_roots.read().clone().unwrap_or_default();
            let mut all_main_changed_paths = prepared.changed_paths.clone();
            for dp in &pick_pending_deletes {
                if !all_main_changed_paths.contains(dp) {
                    all_main_changed_paths.push(dp.clone());
                }
            }
            let (verified_main_prior_fps, validated_non_pc_dsts, pre_existing_companions) =
                if tgt == MAIN_REF {
                    let verified_fps = if !allow_disk_overwrite {
                        Some(super::live_draft::verify_history_apply_main_freshness(
                            s,
                            picks,
                            &all_main_changed_paths,
                        )?)
                    } else {
                        None
                    };
                    let (dsts, comps) = super::live_draft::prevalidate_main_disk_destinations(
                        s,
                        &all_main_changed_paths,
                        &allowed_roots,
                        true,
                    )?;
                    (verified_fps, dsts, comps)
                } else {
                    (
                        None,
                        std::collections::BTreeMap::new(),
                        std::collections::BTreeSet::new(),
                    )
                };

            let prev_tgt_head = s.workspace.history().resolve_ref(tgt).map(str::to_string);
            let prev_main_beat_id = s.workspace.history().live_beat_id().to_string();
            let prev_draft_baselines = s.draft_disk_baselines.clone();
            let prev_beat_baselines = s.beat_disk_baselines.clone();
            // P0-2: Derive Undo before-images from locked `disk_guard.verified_priors()` below!
            // Pre-compute target & pick baselines AND validate mixed-origin same-file provenance
            // against the virtual candidate BEFORE `apply_prepared_commit` mutates the graph, so
            // any rejected composition leaves `beats`, `beat_index`, `next_seq`, `refs`, and
            // baseline maps 100% untouched!
            let precomputed_inherited: Option<std::collections::BTreeMap<String, String>> =
                if tgt != MAIN_REF {
                    let mut target_prev_baselines = prev_tgt_head
                        .as_deref()
                        .map(|h| super::live_draft::resolve_beat_disk_baselines(s, h))
                        .unwrap_or_default();
                    if let Some(existing_ref_map) = s.draft_disk_baselines.get(tgt) {
                        for (k, v) in existing_ref_map {
                            target_prev_baselines
                                .entry(k.clone())
                                .or_insert_with(|| v.clone());
                        }
                    }
                    let pick_resolved_baselines: Vec<(
                        String,
                        std::collections::BTreeMap<String, String>,
                    )> = picks
                        .iter()
                        .map(|p| {
                            (
                                p.beat_id.clone(),
                                super::live_draft::resolve_beat_disk_baselines(s, &p.beat_id),
                            )
                        })
                        .collect();

                    // Simulate post-commit byte hashes per changed path from `prepared.candidate_ops`
                    // on top of the current target view without mutating `GraphHistoryStore`.
                    let mut candidate_shas: std::collections::BTreeMap<String, Option<String>> =
                        std::collections::BTreeMap::new();
                    {
                        let h = s.workspace.history();
                        let base_view = h.project_ref(tgt).unwrap_or_else(|| h.live_view());
                        for ws_path in &prepared.changed_paths {
                            let base_sha = base_view
                                .read_bytes(ws_path)
                                .map(|b| super::sha256_hex(b.as_ref()));
                            candidate_shas.insert(ws_path.clone(), base_sha);
                        }
                        for op in &prepared.candidate_ops {
                            match op {
                                crate::workspace_store::DocOp::PutText { path, content, .. } => {
                                    if let Ok(norm) =
                                        crate::workspace_store::normalize_doc_path(path)
                                    {
                                        candidate_shas.insert(
                                            norm,
                                            Some(super::sha256_hex(content.as_bytes())),
                                        );
                                    }
                                }
                                crate::workspace_store::DocOp::PutBlob { path, bytes, .. } => {
                                    if let Ok(norm) =
                                        crate::workspace_store::normalize_doc_path(path)
                                    {
                                        candidate_shas
                                            .insert(norm, Some(super::sha256_hex(bytes)));
                                    }
                                }
                                crate::workspace_store::DocOp::Delete { path } => {
                                    if let Ok(norm) =
                                        crate::workspace_store::normalize_doc_path(path)
                                    {
                                        candidate_shas.insert(norm, None);
                                    }
                                }
                                crate::workspace_store::DocOp::Move { from, to } => {
                                    if let (Ok(nf), Ok(nt)) = (
                                        crate::workspace_store::normalize_doc_path(from),
                                        crate::workspace_store::normalize_doc_path(to),
                                    ) {
                                        let moved = candidate_shas
                                            .get(&nf)
                                            .cloned()
                                            .unwrap_or_else(|| {
                                                base_view
                                                    .read_bytes(&nf)
                                                    .map(|b| super::sha256_hex(b.as_ref()))
                                            });
                                        candidate_shas.insert(nf, None);
                                        candidate_shas.insert(nt, moved);
                                    }
                                }
                                crate::workspace_store::DocOp::PatchText { path, .. } => {
                                    if let Ok(norm) =
                                        crate::workspace_store::normalize_doc_path(path)
                                    {
                                        // Treat unsimulated PatchText as mixed/distinct so provenance
                                        // checks remain strictly conservative.
                                        candidate_shas.insert(
                                            norm,
                                            Some("__PATCH_TEXT_MIXED__".to_string()),
                                        );
                                    }
                                }
                            }
                        }
                    }

                    let mut inherited = target_prev_baselines.clone();
                    for ws_path in &prepared.changed_paths {
                        let candidate_sha = candidate_shas.get(ws_path).cloned().flatten();
                        let mut exact_pick_fp: Option<String> = None;
                        let mut mixed_pick_fps: Vec<String> = Vec::new();
                        for (bid, bmap) in pick_resolved_baselines.iter().rev() {
                            let Some(fp) = bmap.get(ws_path) else {
                                continue;
                            };
                            let pick_sha = s
                                .workspace
                                .history()
                                .project_beat(bid)
                                .and_then(|v| {
                                    v.read_bytes(ws_path)
                                        .map(|b| super::sha256_hex(b.as_ref()))
                                });
                            if pick_sha == candidate_sha {
                                exact_pick_fp = Some(fp.clone());
                                break;
                            }
                            mixed_pick_fps.push(fp.clone());
                        }
                        if let Some(fp) = exact_pick_fp {
                            inherited.insert(ws_path.clone(), fp);
                        } else {
                            let mut distinct_fps: std::collections::BTreeSet<String> =
                                std::collections::BTreeSet::new();
                            if let Some(target_fp) = target_prev_baselines.get(ws_path) {
                                distinct_fps.insert(target_fp.clone());
                            }
                            for pfp in &mixed_pick_fps {
                                distinct_fps.insert(pfp.clone());
                            }
                            if distinct_fps.len() > 1 && !allow_disk_overwrite {
                                let summary: Vec<String> = distinct_fps
                                    .iter()
                                    .map(|fp| fp.chars().take(12).collect())
                                    .collect();
                                return Err(format!(
                                    "Optimistic concurrency conflict: mixed-origin composition of `{ws_path}` combines incompatible disk baselines ({}). Pass allowDiskOverwrite: true to force.",
                                    summary.join(" vs ")
                                ));
                            }
                            if !target_prev_baselines.contains_key(ws_path) {
                                if let Some(fp) = distinct_fps.into_iter().next() {
                                    inherited.insert(ws_path.clone(), fp);
                                }
                            }
                        }
                    }
                    Some(inherited)
                } else {
                    None
                };

            let take_abort_snap = if tgt != MAIN_REF {
                Some(s.workspace.history().take_abort_snapshot(tgt))
            } else {
                None
            };
            let prev_pending_deletes = s.draft_pending_deletes.clone();
            let candidate_ops_for_tombstones = if tgt != MAIN_REF {
                prepared.candidate_ops.clone()
            } else {
                Vec::new()
            };
            let pre_apply_meta = s.workspace.meta().clone();
            let rollback_snap = s.capture_rollback_snapshot();
            let pre_mutation_tree_sha = s.workspace.history().live_tree_sha256().to_string();
            if tgt == MAIN_REF && !pick_pending_deletes.is_empty() {
                let lv = s.workspace.history().live_view();
                for del_p in &pick_pending_deletes {
                    if lv.effective_doc_ref(del_p).is_some() {
                        prepared.candidate_ops.push(crate::workspace_store::DocOp::Delete {
                            path: del_p.clone(),
                        });
                    }
                }
            }
            s.workspace.history_mut().begin_deferred_compaction();
            let mut res = match crate::history_engine::apply_prepared_commit_with_policy(
                s.workspace.history_mut(),
                prepared,
                author,
                label,
                allow_warnings,
            ) {
                Ok(out) => out,
                Err(err) => {
                    s.maybe_auto_compact_and_prune();
                    return Err(err);
                }
            };
            if tgt == MAIN_REF && !pick_pending_deletes.is_empty() {
                if !res.mutated {
                    let deleted_vec: Vec<String> = pick_pending_deletes.iter().cloned().collect();
                    res = match s.workspace.history_mut().record_disk_delete_checkpoint(
                        author,
                        label,
                        &deleted_vec,
                    ) {
                        Ok(o) => o,
                        Err(err) => {
                            s.maybe_auto_compact_and_prune();
                            return Err(err);
                        }
                    };
                } else {
                    for del_p in &pick_pending_deletes {
                        if !res.changed_paths.contains(del_p) {
                            res.changed_paths.push(del_p.clone());
                        }
                    }
                }
            }
            let mut events = Vec::new();
            let mut restored_payload = None;
            let mut disk_written_paths: Vec<String> = Vec::new();
            let mut durability_warnings: Vec<String> = Vec::new();

            if tgt != MAIN_REF && (res.mutated || !pick_pending_deletes.is_empty()) {
                if !pick_pending_deletes.is_empty() {
                    let entry = s.draft_pending_deletes.entry(tgt.to_string()).or_default();
                    for dp in &pick_pending_deletes {
                        entry.insert(dp.clone());
                    }
                }
                // P0-2: Resolve any stale `draft_pending_deletes` overwritten by Take composition!
                super::live_draft::reconcile_take_pending_deletes_after_ops(
                    s,
                    tgt,
                    &candidate_ops_for_tombstones,
                );
                let inherited = precomputed_inherited.unwrap_or_default();
                if !inherited.is_empty() {
                    if let Some(ref bid) = res.beat_id {
                        s.beat_disk_baselines.insert(bid.clone(), inherited.clone());
                    }
                    s.draft_disk_baselines.insert(tgt.to_string(), inherited);
                }
                match self.persist_live_draft_store_if_disk_backed(s) {
                    Ok(warn) => {
                        if let Some(w) = warn {
                            durability_warnings.push(w);
                        }
                    }
                    Err(err) => {
                        s.draft_disk_baselines = prev_draft_baselines;
                        s.beat_disk_baselines = prev_beat_baselines;
                        s.draft_pending_deletes = prev_pending_deletes;
                        if let Some(snap) = take_abort_snap {
                            s.workspace.history_mut().rollback_failed_take_commit(snap);
                        }
                        return Err(format!("Failed to persist take composition to disk: {err}"));
                    }
                }
                s.maybe_auto_compact_and_prune();
            } else if tgt == MAIN_REF && res.mutated {
                // Shared authoritative commit pipeline: run reactors + authorize ALL reactor-
                // induced metadata paths BEFORE 2PC disk flush and CAS head persistence!
                {
                    let candidate_meta = s.workspace.meta().clone();
                    s.apply_meta(&candidate_meta);
                    s.rev = s.workspace.rev();
                }
                let report = match s.run_candidate_reactors_and_authorize(
                    &self.reactors,
                    &res.changed_paths,
                    WorkspaceChangeReason::Restore,
                    &pre_apply_meta,
                    Some(author),
                    None,
                    true,
                ) {
                    Ok(r) => r,
                    Err(err) => {
                        s.restore_rollback_snapshot(rollback_snap);
                        return Err(err);
                    }
                };
                // P1.13: Use the SAME 2PC disk + CAS publication protocol as Keep whenever this
                // session has a disk persistence anchor so `history_apply(main)` and Keep share
                // one unified disk+CAS durability invariant!
                static APPLY_TX_SEQ: std::sync::atomic::AtomicU64 =
                    std::sync::atomic::AtomicU64::new(1);
                let tx_id = format!(
                    "apply-{}-{}-{}",
                    std::process::id(),
                    super::now_epoch_ms(),
                    APPLY_TX_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
                );
                let cas_commit_marker = match held_persist_lock {
                    Some((ref dir, ref lock)) => {
                        match crate::history_engine::persist::next_head_generation_strict(dir) {
                            Ok(target_gen) => Some(super::DiskTxCasCommitMarker {
                                cas_dir: lock.dir().to_string_lossy().to_string(),
                                target_generation: target_gen,
                                tx_id: tx_id.clone(),
                            }),
                            Err(err) => {
                                s.restore_rollback_snapshot(rollback_snap);
                                return Err(err);
                            }
                        }
                    }
                    None => None,
                };
                let (prepared_disk_commit, disk_guard) =
                    match super::live_draft::flush_main_commit_to_disk_two_phase(
                        s,
                        &res.changed_paths,
                        &validated_non_pc_dsts,
                        &allowed_roots,
                        true,
                        Some(&pre_existing_companions),
                        &pick_pending_deletes,
                        verified_main_prior_fps.as_ref(),
                        cas_commit_marker,
                        &pre_mutation_tree_sha,
                        &pre_apply_meta,
                        held_persist_lock.as_ref().map(|(_, l)| l),
                    ) {
                        Ok(pair) => pair,
                        Err(err) => {
                            s.restore_rollback_snapshot(rollback_snap);
                            return Err(err);
                        }
                    };
                // P0-2 + C6 (`P1-01`): Record locked host-disk provenance & flushed non-`.pc`
                // fingerprints BEFORE persisting CAS `head.json` so restart recovery preserves
                // exact Undo/Redo host-file images (restored cleanly if CAS fails!).
                let prev_beat_host_disk_images = s.beat_host_disk_images.clone();
                let prev_last_disk_flushed_non_pc = s.last_disk_flushed_non_pc.clone();
                let locked_verified_priors = disk_guard.verified_priors();
                let mut prev_disk_images: std::collections::BTreeMap<
                    String,
                    (std::path::PathBuf, Option<Vec<u8>>),
                > = std::collections::BTreeMap::new();
                for (ws_path, dst, _) in &prepared_disk_commit.non_pc_writes {
                    let canon_dst = SessionStore::canonical_or_absolute(dst);
                    if let Some(prior_opt) = locked_verified_priors
                        .get(&canon_dst)
                        .or_else(|| locked_verified_priors.get(dst))
                    {
                        prev_disk_images.insert(ws_path.clone(), (canon_dst, prior_opt.clone()));
                    }
                }
                let new_main_beat_id = s.workspace.history().live_beat_id().to_string();
                super::live_draft::commit_post_publish_disk_images(
                    s,
                    &prev_main_beat_id,
                    &new_main_beat_id,
                    prev_disk_images,
                    &prepared_disk_commit.non_pc_writes,
                );
                for (ws_path, _dst, maybe_bytes) in &prepared_disk_commit.non_pc_writes {
                    let fp = match maybe_bytes {
                        Some(b) => super::sha256_hex(b),
                        None => "__MISSING__".to_string(),
                    };
                    s.last_disk_flushed_non_pc.insert(ws_path.clone(), fp);
                }
                let cas_warn = if let Some((ref dir, ref lock)) = held_persist_lock {
                    match self.persist_live_draft_store_full_with_held_lock_and_tx(
                        s,
                        dir,
                        lock,
                        Some(&tx_id),
                    ) {
                        Ok(warn) => warn,
                        Err(err) => {
                            let rb_err = match disk_guard.rollback(format!(
                                "Failed to persist CAS draft head after history_apply(main): {err}"
                            )) {
                                Err(e) => e,
                                Ok(_) => err,
                            };
                            s.beat_host_disk_images = prev_beat_host_disk_images;
                            s.last_disk_flushed_non_pc = prev_last_disk_flushed_non_pc;
                            s.restore_rollback_snapshot(rollback_snap);
                            return Err(rb_err);
                        }
                    }
                } else {
                    None
                };
                let disk_finalize_warn = if held_persist_lock.is_some() {
                    disk_guard.finalize_after_cas_commit(cas_warn.is_none())
                } else {
                    match disk_guard.finalize_disk_only() {
                        Ok(warn) => warn,
                        Err(err) => Some(err),
                    }
                };
                if let Some(w) = cas_warn {
                    durability_warnings.push(w);
                }
                if let Some(w) = disk_finalize_warn {
                    durability_warnings.push(w);
                }
                let (written_pc, _removed_pc, written_paths, _written_non_pc) =
                    prepared_disk_commit.commit_session_trackers(s);
                s.maybe_auto_compact_and_prune();
                disk_written_paths = written_paths;
                for (rel, _) in &written_pc {
                    if let Some(snap) = s.last_flushed_disk_pc.get_mut(rel) {
                        snap.prev_source = None;
                        snap.flushed_at_ms = 0;
                    }
                }
                let next_meta = s.workspace.meta().clone();
                s.apply_meta(&next_meta);
                // M32 (`P1-04`): Sync `s.rev` and reported response identity from actual post-sync
                // `main` state in case disjoint cooperating-session metadata was merged!
                s.rev = s.workspace.rev();
                let final_beat_id = Some(s.workspace.history().live_beat_id().to_string());
                // M35 (`P0-02`): Record history composition publication through the single session
                // finalizer so reconciler concurrency history + `pc_incarnations` cover ALL applied files!
                let post_apply_meta = s.workspace.meta().clone();
                let apply_meta_paths =
                    crate::history_engine::compose::collect_meta_changed_field_paths(
                        &pre_apply_meta,
                        &post_apply_meta,
                    );
                s.record_workspace_publication(
                    s.rev,
                    author,
                    label,
                    &res.changed_paths,
                    &apply_meta_paths,
                );
                events = report.events;
                restored_payload = Some(json!({
                    "rev": s.rev,
                    "cursor": s.workspace.history_cursor(),
                    "canUndo": s.workspace.can_undo(),
                    "canRedo": s.workspace.can_redo(),
                    "beatId": final_beat_id,
                    "engine": s.engine,
                    "renderModuleId": s.render_module_id,
                    "history": s.workspace.history_summaries(),
                }));
            } else {
                // P2-1: Always clear deferred compaction even on no-op (`!res.mutated`) apply!
                s.maybe_auto_compact_and_prune();
            }

            let raw_res_tree_sha = if tgt == crate::history_engine::MAIN_REF && res.mutated {
                s.workspace.history().live_tree_sha256().to_string()
            } else {
                res.tree_sha256.clone()
            };
            let final_res_rev = if tgt == crate::history_engine::MAIN_REF && res.mutated {
                s.workspace.rev()
            } else {
                res.rev
            };
            let final_res_beat_id = if tgt == crate::history_engine::MAIN_REF && res.mutated {
                Some(s.workspace.history().live_beat_id().to_string())
            } else {
                res.beat_id.clone()
            };
            let effective_res_tree_sha =
                super::live_draft::effective_ref_revision_hash(s, tgt, &raw_res_tree_sha);
            let live_draft_payload = if tgt != crate::history_engine::MAIN_REF && res.mutated {
                Some(json!({
                    "refName": tgt,
                    "beatId": final_res_beat_id,
                    "treeSha256": effective_res_tree_sha,
                    "changedPaths": res.changed_paths,
                    "label": label,
                }))
            } else {
                None
            };
            let out = json!({
                "targetRef": tgt,
                "rev": final_res_rev,
                "beatId": final_res_beat_id,
                "treeSha256": effective_res_tree_sha,
                "effectiveTreeSha256": effective_res_tree_sha,
                "rawTreeSha256": raw_res_tree_sha,
                "changedPaths": res.changed_paths,
                "diskWrittenPaths": disk_written_paths,
                "mutated": res.mutated,
                "durabilityWarnings": durability_warnings,
            });
            (s.rev, out, events, restored_payload, live_draft_payload, s.snapshot_json())
        };

        for ev in events {
            self.emit(session_id, &ev.event_type, rev, ev.payload);
        }
        if let Some(payload) = restored_payload {
            self.emit(session_id, "project_restored", rev, payload);
        }
        if let Some(payload) = live_draft_payload {
            self.emit(session_id, "live_draft_updated", rev, payload);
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
        self.ensure_persisted_drafts_hydrated_for_ref(session_id, None)?;
        let mut guard = self.write_session(session_id)?;
        let s = &mut *guard;
        let prev = s
            .workspace
            .history()
            .get_beat(beat_id)
            .map(|b| (b.bookmarked, b.bookmark_note.clone()));
        let ok = s
            .workspace
            .history_mut()
            .bookmark_beat(beat_id, bookmarked, note);
        if ok {
            if let Err(err) = self.persist_annotation_mutation_if_disk_backed(s, beat_id) {
                if let Some((prev_bookmarked, prev_note)) = prev {
                    s.workspace
                        .history_mut()
                        .bookmark_beat(beat_id, prev_bookmarked, prev_note);
                }
                return Err(err);
            }
        }
        Ok(ok)
    }

    pub fn history_add_beat_note(
        &self,
        session_id: &str,
        beat_id: &str,
        note: BeatNote,
    ) -> Result<bool, String> {
        self.ensure_persisted_drafts_hydrated_for_ref(session_id, None)?;
        let mut guard = self.write_session(session_id)?;
        let s = &mut *guard;
        let prev_len = s
            .workspace
            .history()
            .get_beat(beat_id)
            .map(|b| b.notes.len());
        let ok = s.workspace.history_mut().add_beat_note(beat_id, note);
        if ok {
            if let Err(err) = self.persist_annotation_mutation_if_disk_backed(s, beat_id) {
                if let Some(len) = prev_len {
                    s.workspace
                        .history_mut()
                        .truncate_beat_notes(beat_id, len);
                }
                return Err(err);
            }
        }
        Ok(ok)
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
        self.ensure_persisted_drafts_hydrated_for_ref(session_id, None)?;
        let (owned_view, resolved_rel, project_root, project_fonts) = {
            let guard = self.read_session(session_id)?;
            let s = &*guard;
            let h = s.workspace.history();
            let resolved_beat_id = h
                .refs()
                .get(beat_id)
                .map(String::as_str)
                .unwrap_or(beat_id);
            let view = h
                .project_beat(resolved_beat_id)
                .ok_or_else(|| format!("Unknown beat `{beat_id}`."))?;
            let requested = pc_path.and_then(|raw| {
                let mut s = raw.trim();
                loop {
                    if let Some(rest) = s.strip_prefix('/') {
                        s = rest;
                    } else if let Some(rest) = s.strip_prefix("./") {
                        s = rest;
                    } else {
                        break;
                    }
                }
                if s.is_empty() {
                    return None;
                }
                // Preserve canonical PC-relative nested `pc/...` paths (`pc/card.pc` -> `pc/pc/card.pc`)
                // whenever present in the beat or live tree; only strip one leading `pc/` if a caller
                // passed a workspace-prefixed path and the exact nested path does not exist (`R4-P1-03`).
                let exact_ws = format!("pc/{s}");
                if view.effective_doc_ref(&exact_ws).is_some()
                    || h.live_view().effective_doc_ref(&exact_ws).is_some()
                {
                    return Some(s);
                }
                if let Some(stripped) = s.strip_prefix("pc/") {
                    let stripped_ws = format!("pc/{stripped}");
                    if view.effective_doc_ref(&stripped_ws).is_some()
                        || h.live_view().effective_doc_ref(&stripped_ws).is_some()
                    {
                        return Some(stripped);
                    }
                }
                Some(s)
            });
            let resolved_rel = if let Some(rel) = requested {
                let ws_live = format!("pc/{rel}");
                let traced = h.trace_path_lineage(h.live_beat_id(), resolved_beat_id, &ws_live);
                traced.strip_prefix("pc/").unwrap_or(&traced).to_string()
            } else {
                view.list_pc_rel_paths()
                    .into_iter()
                    .next()
                    .ok_or_else(|| format!("Beat `{beat_id}` has no .pc files."))?
            };
            (
                view.to_owned_view(),
                resolved_rel,
                s.project_root.clone(),
                s.project_fonts.clone(),
            )
        };
        let view = owned_view.as_tree_view();
        self.compile_history_tree_view(
            session_id,
            project_root.as_deref(),
            &project_fonts,
            &view,
            beat_id,
            &resolved_rel,
        )
    }

    /// Background Truth Path for native Element-Scoped Time Machine:
    /// splices ONLY `element_id` from `beat_id` onto live `"main"` via
    /// [`splice_element_time_machine_view`] and compiles that exact immutable `TreeView` through
    /// the universal engine pipeline so settled SwiftUI/Compose frames have 100% real layout reflow.
    pub fn history_compile_spliced_element(
        &self,
        session_id: &str,
        beat_id: &str,
        file: &str,
        element_id: &str,
        pc_path: Option<&str>,
    ) -> Result<Value, String> {
        let (owned_view, resolved_rel, project_root, project_fonts) = {
            let guard = self.read_session(session_id)?;
            let s = &*guard;
            let h = s.workspace.history();
            let view = splice_element_time_machine_view(h, beat_id, file, element_id, true)?;
            let resolved_rel = pc_path
                .map(|p| p.trim_start_matches('/').trim_start_matches("pc/"))
                .filter(|p| !p.is_empty())
                .unwrap_or_else(|| file.trim_start_matches('/').trim_start_matches("pc/"))
                .to_string();
            (
                view.to_owned_view(),
                resolved_rel,
                s.project_root.clone(),
                s.project_fonts.clone(),
            )
        };
        let view = owned_view.as_tree_view();
        self.compile_history_tree_view(
            session_id,
            project_root.as_deref(),
            &project_fonts,
            &view,
            beat_id,
            &resolved_rel,
        )
    }

    fn compile_history_tree_view(
        &self,
        session_id: &str,
        project_root: Option<&std::path::Path>,
        project_fonts: &[paperclip::FontConfig],
        view: &crate::history_engine::TreeView<'_>,
        beat_id: &str,
        resolved_rel: &str,
    ) -> Result<Value, String> {
        let ws_rel = if resolved_rel.starts_with("pc/") {
            resolved_rel.to_string()
        } else {
            format!("pc/{resolved_rel}")
        };
        if view.read_text(&ws_rel).is_none() && view.read_text(resolved_rel).is_none() {
            return Ok(json!({
                "beatId": beat_id,
                "path": resolved_rel,
                "targetId": "html",
                "missingInBeat": true,
                "nodes": [],
                "payload": { "frames": [], "rules": [] },
                "mountedArtifacts": {},
                "scriptHashes": {},
                "diagnostics": [],
            }));
        }
        let graph = paperclip::PcGraph::load(resolved_rel, view)?;
        let engine_files = view.text_map_under("engines/");
        let reg = session_engine_registry(&engine_files);
        let diagnostics = paperclip::validate_graph(&graph, &reg.schema_registry());
        let asset_base = match self.http_base() {
            Some(base) => format!("{base}/api/dotwork/sessions/{session_id}/assets"),
            None => format!("/api/dotwork/sessions/{session_id}/assets"),
        };
        let blob_base = match self.http_base() {
            Some(base) => format!("{base}/api/dotwork/sessions/{session_id}/history/blobs"),
            None => format!("/api/dotwork/sessions/{session_id}/history/blobs"),
        };
        let mut asset_blob_entries: Vec<(String, String)> = Vec::new();
        for (ws_path, doc) in view.list_prefix("assets/") {
            let rel = ws_path.strip_prefix("assets/").unwrap_or(&ws_path).to_string();
            asset_blob_entries.push((rel, doc.sha256.clone()));
            asset_blob_entries.push((ws_path, doc.sha256.clone()));
        }
        let resolver =
            paperclip::HttpUrlAssetResolver::new(asset_base, project_root.map(std::path::Path::to_path_buf))
                .with_blob_hashes(blob_base, asset_blob_entries);
        let compile_ctx = paperclip::engine::EngineCompileContext {
            asset_resolver: Some(&resolver),
            extra_fonts: project_fonts,
            global_styles: &[],
            schema_registry: None,
        };
        let mut compiled = reg.compile_with_mounts(&graph, &compile_ctx)?;
        attach_view_companions_and_assets(&mut compiled.payload, &compiled.target_id, view);
        let script_hashes = crate::history_engine::collect_view_script_hashes(view);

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

        if compiled.target_id == "swiftui" && !compiled.mounted_artifacts.is_empty() {
            let mut extra_assets = view.bytes_map_under("assets/");
            for (rel, bytes) in view.bytes_map_under("engines/") {
                extra_assets.insert(format!("engines/{rel}"), bytes);
            }
            crate::workspace_reactors::enrich_swiftui_mounted_artifacts(
                &graph,
                &mut compiled.mounted_artifacts,
                project_root,
                Some(&extra_assets),
            );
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

    /// Ambiently or explicitly import real Git commit history (+ local Git branches as DAG Takes!)
    /// from `dir` (defaults to the session's `project_root`) strictly read-only into the session DAG.
    pub fn history_import_git(
        &self,
        session_id: &str,
        dir_override: Option<&std::path::Path>,
        opts: &crate::history_engine::GitHistoryOptions,
    ) -> Result<Value, String> {
        let (rev, report, dag_val) = {
            let mut guard = self.write_session(session_id)?;
            let s = &mut *guard;
            let target_dir = dir_override
                .map(std::path::Path::to_path_buf)
                .or_else(|| s.project_root.clone())
                .ok_or_else(|| "Session has no project_root and no Git directory was provided.".to_string())?;
            let report = crate::history_engine::load_git_history_into_store(
                &target_dir,
                s.workspace.history_mut(),
                opts,
            )?;
            s.bump_manifest_version();
            let pub_reader = dotwork_workspace_core::ReaderContext::public(
                self.authority_instance_id().to_string(),
                s.incarnation,
            );
            let proj = crate::projection::SessionProjection::new(s, &pub_reader);
            let h = s.workspace.history();
            let dag_val = json!({
                "rev": s.rev,
                "liveBeatId": h.live_beat_id(),
                "beatCount": proj.authorized_beats().len(),
                "refs": proj.authorized_refs(),
            });
            (s.rev, report, dag_val)
        };
        if let Some(ref rep) = report {
            if !rep.branches_imported.is_empty() {
                if let Some(guard) = self.try_read_session(session_id) {
                    let s = &*guard;
                    let pub_reader = dotwork_workspace_core::ReaderContext::public(
                        self.authority_instance_id().to_string(),
                        s.incarnation,
                    );
                    let (active_takes, refs) =
                        crate::projection::SessionProjection::new(s, &pub_reader)
                            .active_takes_and_refs();
                    let ev = json!({
                        "refs": refs,
                        "activeTakes": active_takes,
                    });
                    drop(guard);
                    self.emit(session_id, "takes_updated", rev, ev);
                }
            }
        }
        Ok(json!({
            "imported": report.is_some(),
            "report": report,
            "dag": dag_val,
        }))
    }

    /// Compact History & Takes briefing embedded into `session_brief` so every connected AI
    /// agent immediately sees active Takes (`ai/*`), bookmarked beats, and user historical comments!
    pub fn history_brief_summary(&self, session_id: &str) -> Option<Value> {
        let _ = self.ensure_persisted_drafts_hydrated_for_ref(session_id, None);
        let s = self.try_read_session(session_id)?;
        let pub_reader = dotwork_workspace_core::ReaderContext::public(
            self.authority_instance_id().to_string(),
            s.incarnation,
        );
        let proj = crate::projection::SessionProjection::new(&s, &pub_reader);
        let (active_takes, _) = proj.active_takes_and_refs();
        let authorized_beats = proj.authorized_beats();
        let annotated_beats: Vec<Value> = authorized_beats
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
            "liveBeatId": s.workspace.history().live_beat_id(),
            "beatCount": authorized_beats.len(),
            "activeTakes": active_takes,
            "annotatedBeats": annotated_beats,
        }))
    }

    /// M33 (`P1-05`): Compact session history keeping at most `keep_unprotected` unprotected beats,
    /// materializing effective host disk-image AND hydrated conflict provenance (including empty
    /// resolution tombstones) onto surviving boundary beats before pruning dropped ancestors!
    pub fn history_compact_session(
        &self,
        session_id: &str,
        keep_unprotected: usize,
    ) -> Result<usize, String> {
        let mut guard = self.write_session(session_id)?;
        let s = &mut *guard;
        Ok(s.compact_history_preserving_provenance(keep_unprotected))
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

/// Resolve the canonical effective revision hash for a [`DraftPick`] (`P1-10`):
/// - When `pick.source_ref` is specified, fold ONLY that Take ref's pending deletions (verifying
///   the ref still points to `pick.beat_id`!).
/// - When `pick.source_ref` is omitted (beat-only pick), never silently union pending deletions
///   across unrelated Take refs sharing `beat_id`: accept when all matching non-`main` refs agree
///   on the exact same pending-delete set, and fail closed with a clear ambiguity error otherwise.
fn effective_hash_for_pick(
    s: &super::Session,
    pick: &DraftPick,
    raw_tree_sha: &str,
) -> Result<String, String> {
    effective_hash_and_pending_deletes_for_pick(s, pick, raw_tree_sha).map(|(h, _)| h)
}

fn effective_hash_and_pending_deletes_for_pick(
    s: &super::Session,
    pick: &DraftPick,
    raw_tree_sha: &str,
) -> Result<(String, Vec<String>), String> {
    effective_hash_pending_and_refs_for_pick(s, pick, raw_tree_sha)
        .map(|(hash, pending, _refs)| (hash, pending))
}

fn effective_hash_pending_and_refs_for_pick(
    s: &super::Session,
    pick: &DraftPick,
    raw_tree_sha: &str,
) -> Result<(String, Vec<String>, Vec<String>), String> {
    if let Some(src_ref) = pick.source_ref.as_deref().map(str::trim).filter(|r| !r.is_empty()) {
        let resolved = s.workspace.history().resolve_ref(src_ref);
        if resolved != Some(pick.beat_id.as_str()) {
            return Err(format!(
                "Pick `sourceRef` `{src_ref}` no longer points to beat `{}`.",
                pick.beat_id
            ));
        }
        let mut pending: Vec<String> = s
            .draft_pending_deletes
            .get(src_ref)
            .map(|set| set.iter().cloned().collect())
            .unwrap_or_default();
        pending.sort();
        return Ok((
            super::live_draft::effective_ref_revision_hash(s, src_ref, raw_tree_sha),
            pending,
            vec![src_ref.to_string()],
        ));
    }
    let mut matching_refs: Vec<String> = s
        .workspace
        .history()
        .refs()
        .iter()
        .filter(|(name, bid)| name.as_str() != MAIN_REF && bid.as_str() == pick.beat_id.as_str())
        .map(|(name, _)| name.clone())
        .collect();
    matching_refs.sort_unstable();
    let mut distinct_pending: Vec<Vec<String>> = Vec::new();
    let mut distinct_conflicts: Vec<Vec<String>> = Vec::new();
    for ref_name in &matching_refs {
        let mut pending: Vec<String> = s
            .draft_pending_deletes
            .get(ref_name)
            .map(|set| set.iter().cloned().collect())
            .unwrap_or_default();
        pending.sort();
        if !distinct_pending.contains(&pending) {
            distinct_pending.push(pending);
        }
        let mut ckeys: Vec<String> = s
            .draft_hydrated_meta_conflicts
            .get(ref_name)
            .map(|list| list.iter().map(|c| format!("{}:{}", c.path, c.reason)).collect())
            .unwrap_or_default();
        ckeys.sort();
        if !distinct_conflicts.contains(&ckeys) {
            distinct_conflicts.push(ckeys);
        }
    }
    if distinct_pending.len() > 1 || distinct_conflicts.len() > 1 {
        return Err(format!(
            "Ambiguous beat-only pick `{}` shared by multiple Take refs ({}) with distinct pending deletions or metadata conflicts; pass explicit `sourceRef`.",
            pick.beat_id,
            matching_refs.join(", ")
        ));
    }
    let pending = distinct_pending.into_iter().next().unwrap_or_default();
    let hash = if pending.is_empty() {
        raw_tree_sha.to_string()
    } else {
        super::live_draft::compute_review_draft_hash(raw_tree_sha, &pending)
    };
    Ok((hash, pending, matching_refs))
}

// (`summarize_active_takes` retired in Phase 6 — all active-take summaries route through `crate::projection::SessionProjection::active_takes_and_refs`.)
