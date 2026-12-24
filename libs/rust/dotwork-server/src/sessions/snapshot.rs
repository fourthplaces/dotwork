//! Session streaming overlays, audience-partitioned live HTML cache, preview cache,
//! reactor execution, and `snapshot_json` extracted from `sessions/mod.rs`.

use super::*;

impl Session {
    /// M33 (`P2-01`): Centralized idle-stream cleanup across expiry, abort, preview, and commit
    /// completion: evicts buffers past `STREAM_IDLE_TTL_MS` AND prunes idle `stream_slot_gens`
    /// whenever the map exceeds 256 entries so generation tracking stays strictly bounded!
    pub(crate) fn prune_idle_stream_slots(&mut self, now_ms: u64) {
        self.streaming_pc_buffers
            .retain(|_, b| now_ms.saturating_sub(b.updated_at_ms) <= STREAM_IDLE_TTL_MS);
        if self.stream_slot_gens.len() > 256 {
            let mut active_slots: std::collections::HashSet<(String, String)> = self
                .streaming_pc_buffers
                .keys()
                .map(|k| (k.actor_id().to_string(), k.stream_id().to_string()))
                .collect();
            for slot in &self.committing_stream_slots {
                active_slots.insert(slot.clone());
            }
            self.stream_slot_gens
                .retain(|k, _| active_slots.contains(k));
        }
    }

    /// Evict abandoned live-streaming buffers past `STREAM_IDLE_TTL_MS` and drop `live_html_cache`
    /// once no active streams remain.
    pub(crate) fn evict_expired_streams(&mut self, now_ms: u64) {
        self.prune_idle_stream_slots(now_ms);
        if self.streaming_pc_buffers.is_empty() {
            self.clear_live_html_cache();
        }
    }

    pub fn has_live_html_cache(&self) -> bool {
        !self.live_html_cache.is_empty()
    }

    pub fn live_html_cache_public(&self) -> Option<&BTreeMap<String, paperclip_html::HtmlCssOutput>> {
        self.live_html_cache
            .get(crate::projection::PUBLIC_AUDIENCE_KEY)
    }

    pub fn live_html_cache_for(
        &self,
        audience_key: &str,
    ) -> Option<&BTreeMap<String, paperclip_html::HtmlCssOutput>> {
        self.live_html_cache.get(audience_key)
    }

    pub fn clear_live_html_cache(&mut self) {
        self.live_html_cache.clear();
    }

    pub fn bump_manifest_version(&mut self) {
        self.manifest_version = self.manifest_version.saturating_add(1);
    }

    /// Bump `projection_gen` (and `manifest_version`) whenever same-tree projection inputs change
    /// (fonts, global styles, token prefix, compiler flags, preview, roles, config, leases).
    pub fn bump_projection_gen(&mut self) {
        self.projection_gen = self.projection_gen.saturating_add(1);
        self.manifest_version = self.manifest_version.saturating_add(1);
        self.compile_cache.clear();
        self.draft_compile_cache.lock().clear();
    }

    /// Construct the complete 9-tuple [`CompileCacheKey`] for a `.pc` compile (Gate B15).
    #[allow(clippy::too_many_arguments)]
    pub fn compile_cache_key(
        &self,
        authority_instance_id: &str,
        pc_rel: &str,
        resolved_ref: &str,
        effective_tree_sha256: &str,
        css_import_path: Option<&str>,
        emit_dev_provenance: bool,
        token_prefix: Option<&str>,
    ) -> CompileCacheKey {
        CompileCacheKey {
            authority_instance_id: authority_instance_id.to_string(),
            workspace_incarnation: self.incarnation,
            pc_rel: pc_rel.to_string(),
            resolved_ref: resolved_ref.to_string(),
            effective_tree_sha256: effective_tree_sha256.to_string(),
            projection_gen: self.projection_gen,
            css_import_path: css_import_path.map(str::to_string),
            emit_dev_provenance,
            token_prefix: token_prefix.map(str::to_string),
        }
    }

    /// Compose all currently active live-streaming buffers into per-file [`paperclip::Document`]
    /// overlays without mutating committed workspace state.
    ///
    /// - Whole-file buffers (`component_name: None`) apply in recency order.
    /// - Component-scoped slice buffers (`component_name: Some(name)`) compose deterministically
    ///   (sorted by `component_name`, then `stream_id`) onto the latest committed `Document` for
    ///   `path` (or the latest whole-file stream if one is active), so N parallel workers
    ///   streaming into the same file never overwrite each other, never jitter artboard order,
    ///   and never clobber concurrent human edits.
    pub(crate) fn compose_streaming_overlays(&self) -> BTreeMap<String, paperclip::Document> {
        let mut whole_by_path: BTreeMap<String, Vec<&StreamPcBuffer>> = BTreeMap::new();
        let mut slices_by_path: BTreeMap<String, Vec<&StreamPcBuffer>> = BTreeMap::new();
        let mut all_paths: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();

        for buf in self.streaming_pc_buffers.values() {
            let norm = paperclip::semantic::normalize_path(&buf.path);
            all_paths.insert(norm.clone());
            if buf.component_name.is_some() {
                slices_by_path.entry(norm).or_default().push(buf);
            } else {
                whole_by_path.entry(norm).or_default().push(buf);
            }
        }

        let mut overlays = BTreeMap::new();
        for norm in all_paths {
            let mut base_doc: Option<paperclip::Document> = None;

            if let Some(mut wholes) = whole_by_path.remove(&norm) {
                wholes.sort_by_key(|b| (b.updated_at_ms, b.stream_id.as_str()));
                for buf in wholes {
                    if let Some(ref doc) = buf.parsed {
                        base_doc = Some(doc.clone());
                    } else if let Ok((doc, _)) =
                        paperclip::parse_document_streaming(&buf.content, &buf.path)
                    {
                        base_doc = Some(doc);
                    }
                }
            }

            if let Some(mut slices) = slices_by_path.remove(&norm) {
                // Deterministic order by component name so parallel workers never swap DOM order!
                slices.sort_by(|a, b| {
                    a.component_name
                        .as_deref()
                        .cmp(&b.component_name.as_deref())
                        .then_with(|| a.stream_id.cmp(&b.stream_id))
                });

                let mut composed = base_doc
                    .or_else(|| {
                        let committed = self.workspace.read_text(&format!("pc/{norm}"))?;
                        paperclip::parse_document(&committed, &norm)
                            .ok()
                            .or_else(|| {
                                paperclip::parse_document_streaming(&committed, &norm)
                                    .ok()
                                    .map(|(d, _)| d)
                            })
                    })
                    .unwrap_or_else(|| {
                        let first_target = slices
                            .iter()
                            .find_map(|b| b.parsed.as_ref().and_then(|d| d.target.clone()));
                        paperclip::Document {
                            target: first_target,
                            ..Default::default()
                        }
                    });

                for buf in slices {
                    let Some(ref slice_doc) = buf.parsed else {
                        continue;
                    };
                    for imp in &slice_doc.imports {
                        if !composed
                            .imports
                            .iter()
                            .any(|e| e.namespace == imp.namespace || e.path == imp.path)
                        {
                            composed.imports.push(imp.clone());
                        }
                    }
                    let target_name = buf.component_name.as_deref();
                    let comp = target_name
                        .and_then(|n| slice_doc.components.iter().find(|c| c.name == n))
                        .or_else(|| slice_doc.components.first());
                    if let Some(comp) = comp {
                        if let Some(existing) = composed
                            .components
                            .iter_mut()
                            .find(|c| c.name == comp.name)
                        {
                            *existing = comp.clone();
                        } else {
                            composed.components.push(comp.clone());
                        }
                    }
                }
                overlays.insert(norm, composed);
            } else if let Some(doc) = base_doc {
                overlays.insert(norm, doc);
            }
        }
        overlays
    }

    /// Pre-parsed [`paperclip::Document`] overlays for all active non-expired live streams.
    pub(crate) fn active_streaming_overlays(
        &mut self,
        now_ms: u64,
    ) -> BTreeMap<String, paperclip::Document> {
        self.evict_expired_streams(now_ms);
        self.compose_streaming_overlays()
    }

    /// Committed `pc/` files overlaid with any active tolerant-parsed live-streaming buffers
    /// (composing per-slice streams deterministically onto the latest committed AST).
    pub(crate) fn effective_pc_files(&self) -> BTreeMap<String, String> {
        let mut files = self.workspace.text_map_under("pc/");
        for (norm, doc) in self.compose_streaming_overlays() {
            files.insert(norm, paperclip::serialize_document(&doc));
        }
        files
    }

    /// Re-resolve every HTML Room comment anchor against the current committed `.pc` files.
    /// Marks anchors `orphaned = true` when their file or component no longer exists instead of
    /// letting pins silently drift onto unrelated nodes.
    pub(crate) fn reconcile_room_anchors(&mut self) -> bool {
        if !self
            .room
            .threads
            .values()
            .any(|t| matches!(t.anchor, Some(ThreadAnchor::Html { .. })))
        {
            return false;
        }
        let pc_files = self.workspace.text_map_under("pc/");
        if pc_files.is_empty() {
            return false;
        }
        let mut components_by_file: BTreeMap<String, Vec<(String, Vec<String>)>> = BTreeMap::new();
        for (rel, src) in &pc_files {
            if let Ok(doc) = paperclip::parse_document(src, rel) {
                let mut comps = Vec::new();
                for c in &doc.components {
                    let mut ids = Vec::new();
                    if let Some(ref root) = c.render {
                        collect_element_ids(root, &mut ids);
                    }
                    comps.push((c.name.clone(), ids));
                }
                components_by_file.insert(rel.clone(), comps);
            }
        }

        let mut changed = false;
        for thread in self.room.threads.values_mut() {
            let Some(ThreadAnchor::Html {
                file,
                source_file,
                component,
                source_id_hint,
                orphaned,
                ..
            }) = thread.anchor.as_mut()
            else {
                continue;
            };
            let clean_file = file.trim_start_matches('/').trim_start_matches("pc/");
            let clean_source_file = source_file
                .as_deref()
                .map(|f| f.trim_start_matches('/').trim_start_matches("pc/"))
                .filter(|f| !f.is_empty());
            let matched = if !clean_file.is_empty() {
                components_by_file.get(clean_file).and_then(|comps| {
                    if component.is_empty() {
                        Some(true)
                    } else {
                        comps.iter().find(|(name, _)| name == component).map(|(_, ids)| {
                            if let Some(hint) = source_id_hint.as_deref() {
                                let hint_exists_in_entry = ids.iter().any(|id| id == hint);
                                let hint_exists_in_source = clean_source_file
                                    .and_then(|sf| components_by_file.get(sf))
                                    .is_some_and(|src_comps| {
                                        src_comps
                                            .iter()
                                            .any(|(_, sids)| sids.iter().any(|id| id == hint))
                                    });
                                if !hint_exists_in_entry && !hint_exists_in_source {
                                    // Clear stale source_id_hint while staying anchored to the surviving component!
                                    *source_id_hint = None;
                                }
                            }
                            true
                        })
                    }
                })
            } else if !component.is_empty() {
                components_by_file.iter().find_map(|(f, comps)| {
                    comps.iter().find(|(name, _)| name == component).map(|_| {
                        *file = f.clone();
                        true
                    })
                })
            } else {
                Some(true)
            };

            let next_orphaned = !matched.unwrap_or(false);
            if *orphaned != next_orphaned {
                *orphaned = next_orphaned;
                changed = true;
            }
        }
        changed
    }
}

fn collect_element_ids(el: &paperclip::ElementNode, out: &mut Vec<String>) {
    if !el.id.is_empty() {
        out.push(el.id.clone());
    }
    for ch in &el.children {
        collect_child_ids(ch, out);
    }
}

fn collect_child_ids(ch: &paperclip::ChildNode, out: &mut Vec<String>) {
    match ch {
        paperclip::ChildNode::Element(el) => collect_element_ids(el, out),
        paperclip::ChildNode::Text { id, .. } => {
            if !id.is_empty() {
                out.push(id.clone());
            }
        }
        paperclip::ChildNode::Slot { id, children, .. }
        | paperclip::ChildNode::Insert { id, children, .. } => {
            if !id.is_empty() {
                out.push(id.clone());
            }
            for c in children {
                collect_child_ids(c, out);
            }
        }
    }
}

impl Session {
    pub(super) fn active_design(&self) -> Option<&SessionDesign> {
        self.designs
            .iter()
            .find(|d| d.id == self.active_design_id)
            .or_else(|| self.designs.first())
    }

    pub(super) fn active_design_mut(&mut self) -> Result<&mut SessionDesign, String> {
        let active = self.active_design_id.clone();
        if let Some(idx) = self.designs.iter().position(|d| d.id == active) {
            return Ok(&mut self.designs[idx]);
        }
        self.designs
            .first_mut()
            .ok_or_else(|| "No design loaded in this session.".to_string())
    }

    /// Class A authored/imported `preview.png` document inside the versioned Merkle tree.
    pub(crate) fn authored_preview_png(&self) -> Option<Vec<u8>> {
        self.workspace.read_bytes("preview.png").map(|b| b.to_vec())
    }

    /// Resolve effective preview PNG for public observation/export: checks Class B audience-scoped
    /// runtime `PreviewCache` for the current `live_tree_sha256` first, then falls back to Class A
    /// authored `preview.png` (and latest public runtime capture if offline).
    pub(crate) fn preview_png(&self) -> Option<Vec<u8>> {
        let tree_sha = self.workspace.history().live_tree_sha256();
        self.preview_cache
            .get(self.incarnation, "public", crate::history_engine::MAIN_REF, tree_sha)
            .or_else(|| self.authored_preview_png())
            .or_else(|| {
                self.preview_cache.get_latest_for_audience(
                    self.incarnation,
                    "public",
                    crate::history_engine::MAIN_REF,
                )
            })
    }

    /// Store a Class B ephemeral runtime viewport PNG strictly inside audience-scoped
    /// [`PreviewCache`] — ZERO mutation to `live_docs`, `live_tree_sha256`, or `main_rev`
    /// (Gates A5 & B7!).
    pub(crate) fn set_runtime_preview_png(&self, audience_key: &str, ref_name: &str, bytes: &[u8]) {
        let tree_sha = self
            .workspace
            .history()
            .resolve_ref(ref_name)
            .and_then(|bid| self.workspace.history().get_beat(bid))
            .map(|b| b.tree_sha256.as_str())
            .unwrap_or_else(|| self.workspace.history().live_tree_sha256());
        self.preview_cache
            .put(self.incarnation, audience_key, ref_name, tree_sha, bytes);
    }

    pub(super) fn capture_meta(&self) -> ProjectMetaState {
        self.capture_meta_with(None, None)
    }

    pub(super) fn capture_meta_with(
        &self,
        designs_override: Option<&[SessionDesign]>,
        pc_entries_override: Option<&[PcEntrypoint]>,
    ) -> ProjectMetaState {
        let designs = designs_override.unwrap_or(&self.designs);
        let pc_entries = pc_entries_override.unwrap_or(&self.pc_entries);
        let design_states = designs
            .iter()
            .map(|d| {
                (
                    d.id.clone(),
                    DesignMetaState {
                        params: d.params.clone(),
                        roles: d.roles.clone(),
                        scene: d.scene.clone(),
                        active_trigger: d.active_trigger.clone(),
                    },
                )
            })
            .collect();
        ProjectMetaState {
            engine: self.engine.clone(),
            render_module_id: self.render_module_id.clone(),
            active_design_id: self.active_design_id.clone(),
            last_style_id: self.last_style_id.clone(),
            pc_entries: pc_entries.to_vec(),
            design_states,
            design_membership: self.workspace.meta().design_membership.clone(),
        }
    }

    pub(super) fn apply_meta(&mut self, meta: &ProjectMetaState) {
        self.engine = meta.engine.clone();
        self.render_module_id = meta.render_module_id.clone();
        self.active_design_id = meta.active_design_id.clone();
        self.last_style_id = meta.last_style_id.clone();
        self.pc_entries = meta.pc_entries.clone();
        // C9 (`P1-04`): Restore any archived `SessionDesign` present in `meta.design_states` and
        // archive any live `SessionDesign` absent from `meta.design_states` (when design_states is
        // populated or designs were previously removed) so Undo/Redo of `design.remove` is exact!
        if !self.removed_designs.is_empty() {
            for id in meta.design_states.keys() {
                if !self.designs.iter().any(|d| d.id == *id) {
                    if let Some(restored) = self.removed_designs.remove(id) {
                        self.designs.push(restored);
                    }
                }
            }
            if !meta.design_states.is_empty() {
                let mut kept = Vec::with_capacity(self.designs.len());
                for d in self.designs.drain(..) {
                    if meta.design_states.contains_key(&d.id) {
                        kept.push(d);
                    } else {
                        self.removed_designs.insert(d.id.clone(), d);
                    }
                }
                self.designs = kept;
            }
        }
        for d in &mut self.designs {
            if let Some(st) = meta.design_states.get(&d.id) {
                d.params = st.params.clone();
                d.roles = st.roles.clone();
                d.scene = st.scene.clone();
                d.active_trigger = st.active_trigger.clone();
            }
        }
    }

    pub(super) fn run_reactors(
        &mut self,
        reactors: &WorkspaceReactorRegistry,
        changed_paths: &[String],
        reason: WorkspaceChangeReason,
    ) -> ReactorReport {
        let allow_meta_mutation = matches!(
            reason,
            WorkspaceChangeReason::Commit | WorkspaceChangeReason::Restore
        );
        self.run_reactors_with_meta_policy(reactors, changed_paths, reason, allow_meta_mutation)
    }

    /// Execute workspace reactors with an explicit metadata-mutation policy:
    /// - `allow_meta_mutation = true` (new `Commit` / `Keep` / `history_apply` beats): applies
    ///   reactor-derived `pc_entries`, `inferred_engine`, and `skin_param_updates` to both
    ///   `Session` fields and authoritative `self.workspace.meta()` so they can be lock-checked
    ///   and persisted atomically before any host disk write.
    /// - `allow_meta_mutation = false` (`Undo` / `Redo` / `restore_history` checkpoint navigation):
    ///   rebuilds derived runtime projections (`html_cache`, `mount_index`, bundler events) while
    ///   preserving the restored historical beat's authoritative `self.workspace.meta()` verbatim
    ///   (zero session-vs-history divergence, fixing C6 `P1-04`).
    pub(super) fn run_reactors_with_meta_policy(
        &mut self,
        reactors: &WorkspaceReactorRegistry,
        changed_paths: &[String],
        reason: WorkspaceChangeReason,
        allow_meta_mutation: bool,
    ) -> ReactorReport {
        let prev_pc_entries = self.pc_entries.clone();
        let mut report = {
            let mut ctx = ReactorContext {
                workspace: &mut self.workspace,
                html_cache: &mut self.html_cache,
                pc_ast_cache: self.pc_ast_cache.get_mut(),
                pc_entries: &mut self.pc_entries,
                mount_index: &mut self.mount_index,
                project_root: self.project_root.as_deref(),
                current_engine: self.engine.as_deref(),
                rev: self.rev,
                reason,
            };
            reactors.react(&mut ctx, changed_paths)
        };
        self.reconcile_live_html_after_commit(&mut report);
        if !allow_meta_mutation {
            // Pure checkpoint navigation MUST NOT let reactors mutate `pc_entries`, `engine`, or
            // `d.params` away from the restored beat's authoritative `workspace.meta()`!
            self.pc_entries = prev_pc_entries;
            return report;
        }
        let mut meta_dirty = self.pc_entries != prev_pc_entries;
        if let Some(ref eng) = report.inferred_engine {
            if self.engine.as_deref() != Some(eng.as_str()) {
                self.engine = Some(eng.clone());
                meta_dirty = true;
            }
        }
        if !report.skin_param_updates.is_empty() {
            if let Ok(d) = self.active_design_mut() {
                for (k, v) in &report.skin_param_updates {
                    d.params.insert(k.clone(), v.clone());
                }
                meta_dirty = true;
            }
        }
        if meta_dirty {
            let updated_meta = self.capture_meta();
            self.workspace.update_current_meta(updated_meta);
        }
        report
    }

    /// Enforce the Client-View Diff Invariant across commits while live streaming is active:
    ///
    /// Whenever `self.live_html_cache` is `Some(...)`, connected Studio clients' DOMs currently
    /// display `live_html_cache` rather than committed `self.html_cache`.
    /// - If sibling streams are STILL active: keep committed `self.html_cache` pure while diffing
    ///   `live_html_cache` against `[new committed + remaining active streams]` so sibling
    ///   streaming components NEVER blink or vanish when one slice commits or the human edits.
    /// - If the last active stream just cleared: bridge connected clients smoothly from
    ///   `prev_live -> new committed html_cache` (zero duplicate nodes / index mismatch), then
    ///   drop `self.live_html_cache`.
    fn reconcile_live_html_after_commit(&mut self, report: &mut ReactorReport) {
        if self.live_html_cache.is_empty() {
            return;
        }
        let now = now_epoch_ms();
        self.prune_idle_stream_slots(now);

        let mut canvas_set = std::collections::BTreeSet::new();
        for k in report.html_outputs_by_canvas.keys() {
            canvas_set.insert(k.clone());
        }
        for k in report.html_patches_by_canvas.keys() {
            canvas_set.insert(k.clone());
        }
        let canvases: Vec<String> = canvas_set.into_iter().collect();
        if canvases.is_empty() {
            if self.streaming_pc_buffers.is_empty() {
                self.live_html_cache.clear();
            }
            return;
        }

        if !self.streaming_pc_buffers.is_empty() {
            let overlays = self.compose_streaming_overlays();
            let live_view = self.workspace.history().live_view();
            let live_cache = self
                .live_html_cache
                .entry(crate::projection::PUBLIC_AUDIENCE_KEY.to_string())
                .or_insert_with(|| self.html_cache.clone());
            let batch = crate::workspace_reactors::lower_and_diff_html_entries_with_overlays(
                &live_view,
                &canvases,
                live_cache,
                self.pc_ast_cache.get_mut(),
                &overlays,
            );
            report.html_output = batch.html_output;
            report.html_outputs_by_canvas = batch.html_outputs_by_canvas;
            report.html_patches = batch.html_patches;
            report.html_patches_by_canvas = batch.html_patches_by_canvas;
            for env in batch.live_envelopes {
                if !report.live_envelopes.iter().any(|e| e.file == env.file) {
                    report.live_envelopes.push(env);
                }
            }
        } else {
            let prev_live = self
                .live_html_cache
                .remove(crate::projection::PUBLIC_AUDIENCE_KEY)
                .unwrap_or_default();
            self.live_html_cache.clear();
            let mut bridged_by_canvas: BTreeMap<String, Vec<paperclip_html::HtmlPatch>> =
                BTreeMap::new();
            let mut first_patches: Option<Vec<paperclip_html::HtmlPatch>> = None;
            for canvas in &canvases {
                let Some(committed_out) = self.html_cache.get(canvas) else {
                    continue;
                };
                let patches = match prev_live.get(canvas) {
                    Some(ephemeral_out) => paperclip_html::diff_html(ephemeral_out, committed_out),
                    None => report
                        .html_patches_by_canvas
                        .get(canvas)
                        .cloned()
                        .unwrap_or_default(),
                };
                if !patches.is_empty() && first_patches.is_none() {
                    first_patches = Some(patches.clone());
                }
                // Always record the bridged canvas key (even when `patches` is empty `[]`) and
                // strip any stale cold `html_outputs_by_canvas` entry so Studio knows the client
                // DOM is already in exact sync and does NOT fall back to HTTP `compilePcFile` +
                // full Shadow DOM teardown!
                bridged_by_canvas.insert(canvas.clone(), patches);
                report.html_outputs_by_canvas.remove(canvas);
            }
            if report.html_outputs_by_canvas.is_empty() {
                report.html_output = None;
            }
            report.html_patches = first_patches;
            report.html_patches_by_canvas = bridged_by_canvas;
        }

        for ev in &mut report.events {
            if ev.event_type == "pc_updated" {
                if let Some(obj) = ev.payload.as_object_mut() {
                    obj.insert("htmlOutput".into(), json!(report.html_output));
                    obj.insert(
                        "htmlOutputsByCanvas".into(),
                        json!(report.html_outputs_by_canvas),
                    );
                    obj.insert(
                        "htmlPatches".into(),
                        if report.html_patches_by_canvas.is_empty() {
                            json!(report.html_patches)
                        } else {
                            Value::Null
                        },
                    );
                    obj.insert(
                        "htmlPatchesByCanvas".into(),
                        json!(report.html_patches_by_canvas),
                    );
                    obj.insert("liveEnvelopes".into(), json!(report.live_envelopes));
                }
            }
        }
    }

    pub fn snapshot_json(&self) -> Value {
        let designs: Vec<Value> = self
            .designs
            .iter()
            .map(|d| {
                json!({
                    "id": d.id,
                    "name": d.name,
                    "skinHash": d.skin_hash,
                    "triggers": d.triggers,
                })
            })
            .collect();

        let active = self.active_design().map(|d| {
            let slot_data_urls: Map<String, Value> = d
                .slot_assets
                .iter()
                .map(|(k, (mime, bytes))| {
                    (k.clone(), Value::String(format!("data:{mime};base64,{}", B64.encode(bytes))))
                })
                .collect();
            json!({
                "id": d.id,
                "name": d.name,
                "skinHash": d.skin_hash,
                "interface": d.interface,
                "defaultRoles": d.default_roles,
                "params": d.params,
                "roles": d.roles,
                "scene": d.scene,
                "drivers": d.drivers,
                "triggers": d.triggers,
                "activeTrigger": d.active_trigger,
                "slotDataUrls": slot_data_urls,
                "bundleJson": d.bundle_json,
            })
        });

        let style_suggestions = if self.sources.is_empty() {
            None
        } else {
            Some(ingest::suggest_styles_for_sources(&self.sources))
        };
        let conversation_summary: Vec<Value> = self
            .room
            .legacy_conversation_summary()
            .into_iter()
            .map(|(thread, count, last_at_ms)| {
                json!({
                    "thread": thread,
                    "count": count,
                    "lastAtMs": last_at_ms,
                })
            })
            .collect();

        let pc_paths: Vec<String> = self
            .workspace
            .list_prefix("pc/")
            .into_iter()
            .filter_map(|(p, _)| p.strip_prefix("pc/").map(str::to_string))
            .collect();
        let active_pc_path =
            pc_live::resolve_pc_entry_path_from_paths(&self.pc_entries, &pc_paths, None).ok();
        let code_paths: Vec<String> = self
            .workspace
            .list_prefix("code/")
            .into_iter()
            .filter_map(|(p, _)| p.strip_prefix("code/").map(str::to_string))
            .collect();
        let engine_paths: Vec<String> = self
            .workspace
            .list_prefix("engines/")
            .into_iter()
            .filter_map(|(p, _)| p.strip_prefix("engines/").map(str::to_string))
            .collect();
        let custom_engines: Vec<Value> = if engine_paths.is_empty() {
            Vec::new()
        } else {
            pc_live::custom_engines_summary(&self.workspace.text_map_under("engines/"))
        };

        let active_target_id: Option<String> = self
            .pc_entries
            .iter()
            .find(|e| e.active)
            .or_else(|| self.pc_entries.first())
            .map(|e| e.target.clone())
            .or_else(|| match self.engine.as_deref() {
                Some("render-module") => Some("dotwork/skin".to_string()),
                Some("html") => Some("html".to_string()),
                Some("particle") => Some("dotwork/brushwork".to_string()),
                Some(other) => Some(other.to_string()),
                None => None,
            });

        let active_pc_disk = active_pc_path.as_deref().and_then(|rel| {
            let clean = rel.trim_start_matches('/').trim_start_matches("pc/");
            if let Some(ref root) = self.project_root {
                let c = root.join(clean);
                if c.is_file() {
                    return Some(c);
                }
            }
            if let Some(ref src) = self.source_path {
                if src.is_file() {
                    return Some(src.clone());
                }
                let c = src.join(clean);
                if c.is_file() {
                    return Some(c);
                }
            }
            None
        });
        let surface_runner = active_target_id
            .as_deref()
            .and_then(|tid| crate::surface_runner::describe_runner(tid, active_pc_disk.as_deref()));

        let dw_surface_cfg = self
            .project_root
            .as_deref()
            .or_else(|| {
                self.source_path
                    .as_deref()
                    .map(|p| if p.is_dir() { p } else { p.parent().unwrap_or(p) })
            })
            .map(|root| dotwork_env::load_confined_project_config(root).1);
        let surface_web = if let Some(ref managed) = self.managed_web_stage {
            Some(json!({
                "stageUrl": managed.stage_url,
                "sandbox": dw_surface_cfg.as_ref().and_then(|c| c.surface.web.sandbox.clone()),
                "managed": true,
            }))
        } else {
            dw_surface_cfg.and_then(|cfg| {
                cfg.surface.web.stage_url.map(|stage_url| {
                    json!({
                        "stageUrl": stage_url,
                        "sandbox": cfg.surface.web.sandbox,
                    })
                })
            })
        };

        json!({
            "sessionId": self.id,
            "title": self.title,
            "engine": self.engine,
            "targetId": active_target_id,
            "surfaceRunner": surface_runner,
            "surfaceWeb": surface_web,
            "renderModuleId": self.render_module_id,
            "activePcPath": active_pc_path,
            "rev": self.rev,
            "activeDesignId": self.active_design_id,
            "canUndo": self.workspace.can_undo(),
            "canRedo": self.workspace.can_redo(),
            "historyCursor": self.workspace.history_cursor(),
            "history": self.workspace.history_summaries(),
            "focus": self.focus.lean_presence(),
            "awareness": self
                .roster
                .read()
                .to_participant_presences(now_epoch_ms())
                .into_iter()
                .map(|p| p.lean_snapshot())
                .collect::<Vec<_>>(),
            "staging": self.staging.public_only_projection(),
            "reconciler": {
                "locks": self.reconciler.active_locks(),
                "leases": self.reconciler.active_leases(),
                "recentTx": self
                    .reconciler
                    .entries()
                    .iter()
                    .rev()
                    .take(20)
                    .map(crate::reconciler::ReconcileEntry::summary)
                    .collect::<Vec<_>>(),
            },
            "sources": self.sources,
            "pcEntries": self.pc_entries,
            "pcPaths": pc_paths,
            "codePaths": code_paths,
            "enginePaths": engine_paths,
            "customEngines": custom_engines,
            "docCount": self.workspace.list_all().len(),
            "conversations": conversation_summary,
            "styleSuggestions": style_suggestions,
            "designs": designs,
            "activeDesign": active,
        })
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PaintAssetRequest {
    pub name: String,
    pub prompt: String,
    #[serde(default = "default_true_flag")]
    pub match_canvas_style: bool,
    #[serde(default = "default_true_flag")]
    pub cutout: bool,
    #[serde(default)]
    pub max_dots: Option<usize>,
    #[serde(default)]
    pub insert_into_scene: Option<String>,
    #[serde(default)]
    pub at: Option<[f64; 2]>,
    #[serde(default)]
    pub size: Option<f64>,
}

fn default_true_flag() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PaintAssetResult {
    pub asset_path: String,
    pub painting_key: String,
    pub painting_path: String,
    pub component_name: String,
    pub slug: String,
    pub dot_count: usize,
    pub cutout_applied: bool,
    pub palette: Vec<String>,
    pub inserted_into_scene: Option<String>,
    pub rev: u64,
    #[serde(skip_serializing)]
    pub png_bytes: Vec<u8>,
}

pub(crate) use live_draft::live_draft_persist_dir as live_draft_persist_dir_pub;

/// Re-exported OS-boundary 2PC disk-tx & fault-injection primitives from Organ 2
/// (`dotwork-workspace-store` — `sessions/disk_tx.rs` deleted in Phase 5!).
pub use dotwork_workspace_store::{
    TestDiskBatchFault, TestDiskBatchFaultGuard, __test_install_disk_batch_fault,
};
pub(crate) use dotwork_workspace_store::{
    acquire_physical_dest_locks, apply_disk_batch_atomic_two_phase,
    apply_disk_batch_atomic_with_journal_checked, check_no_unresolved_dest_owner_locked,
    maybe_inject_test_cas_dir_sync_fault, maybe_inject_test_cas_pre_rename_fault,
    recover_pending_disk_tx_if_present, DiskBatchOp, DiskTxCasCommitMarker, PreparedDiskTxCommit,
};
