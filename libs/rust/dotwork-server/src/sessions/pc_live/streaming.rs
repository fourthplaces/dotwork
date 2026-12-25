//! Live `.pc` chunk streaming, tolerant preview overlays, and generation-fenced stream aborts.

use super::*;

impl SessionStore {
    /// Stream real-time `.pc` edits (IDE keystrokes or frontier-model token chunks) directly to the
    /// live Studio canvas via tolerant AST recovery + incremental `HtmlPatch` diffing without
    /// polluting undo history. `mode`: `"replace" | "append" | "commit" | "abort"`.
    pub fn stream_pc_chunk(
        &self,
        session_id: &str,
        rel_path: &str,
        mode: &str,
        chunk: &str,
        author: &str,
    ) -> Result<Value, String> {
        self.stream_pc_chunk_with_options(
            session_id,
            rel_path,
            mode,
            chunk,
            Actor::from_origin(author),
            None,
            None,
            false,
        )
    }

    /// Ultra-fast ephemeral preview frame for live AI token-to-canvas streaming (20fps):
    /// skips full cross-file lint diagnostics and no-op WS broadcasts while reusing the exact
    /// tolerant `parse_document_streaming` + isolated `live_html_cache` + `diff_html` pipeline.
    pub fn stream_pc_preview_chunk(
        &self,
        session_id: &str,
        rel_path: &str,
        chunk: &str,
        actor: Actor,
        stream_id: &str,
    ) -> Result<Value, String> {
        self.stream_pc_chunk_inner(
            session_id,
            rel_path,
            "replace",
            chunk,
            actor,
            Some(stream_id),
            None,
            false,
            true,
        )
    }

    /// Clear an active ephemeral streaming preview entry right before an authoritative commit
    /// (`project_write_pc` or `upsert_ui_slices`). Intentionally leaves `live_html_cache` intact
    /// so the immediately following `run_reactors` bridges connected clients smoothly from
    /// `live_html_cache -> new committed (+ any remaining sibling streams)` before dropping it.
    ///
    /// M28 (`P1-07`): Requires the exact `(actor_id, stream_id)` ownership key so one actor's
    /// cleanup can NEVER remove another actor's stream that shares the same `stream_id`.
    pub fn clear_streaming_preview(&self, session_id: &str, actor_id: &str, stream_id: &str) {
        if let Some(mut s) = self.try_write_session(session_id) {
            s.streaming_pc_buffers
                .retain(|k, _| !(k.actor_id() == actor_id && k.stream_id() == stream_id));
            // M34 (`P2-05`): Remove idle generation record for the cleared preview slot and invoke
            // centralized idle-stream cleanup so cleared preview slots never leak memory!
            let slot_key = (actor_id.to_string(), stream_id.to_string());
            if !s.committing_stream_slots.contains(&slot_key)
                && !s
                    .streaming_pc_buffers
                    .keys()
                    .any(|k| k.actor_id() == actor_id && k.stream_id() == stream_id)
            {
                s.stream_slot_gens.remove(&slot_key);
            }
            s.prune_idle_stream_slots(now_epoch_ms());
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn stream_pc_chunk_with_options(
        &self,
        session_id: &str,
        rel_path: &str,
        mode: &str,
        chunk: &str,
        actor: Actor,
        stream_id: Option<&str>,
        base_rev: Option<u64>,
        include_snapshot: bool,
    ) -> Result<Value, String> {
        self.stream_pc_chunk_inner(
            session_id,
            rel_path,
            mode,
            chunk,
            actor,
            stream_id,
            base_rev,
            include_snapshot,
            false,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn stream_pc_chunk_inner(
        &self,
        session_id: &str,
        rel_path: &str,
        mode: &str,
        chunk: &str,
        actor: Actor,
        stream_id: Option<&str>,
        base_rev: Option<u64>,
        include_snapshot: bool,
        fast_preview: bool,
    ) -> Result<Value, String> {
        let typed_rel = self.parse_session_pc_rel(session_id, rel_path);
        let clean = typed_rel.as_str();
        if clean.is_empty() || clean.contains("..") {
            return Err(format!("Invalid .pc path \"{rel_path}\"."));
        }
        let sid_key = stream_id
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| format!("{}:{clean}", actor.id));
        let slot_key = (actor.id.clone(), sid_key.clone());
        // M27/M30 (`P0-6`, `P1-03`): Typed key separating whole-file vs component-slice streams!
        let buf_key = crate::sessions::StreamBufferKey::WholeFile {
            actor_id: actor.id.clone(),
            stream_id: sid_key.clone(),
        };

        if mode == "commit" {
            let now = now_epoch_ms();
            // M30 (`P1-02`) + M31 (`P1-03`): Guard the slot against concurrent whole-file or
            // component-slice re-entry while `write_pc_file_reconciled_typed` runs AND fence
            // failure rollback by the monotonic per-slot generation so a failed commit can NEVER
            // resurrect an older buffer after an intervening start/abort cycle!
            let (final_content, effective_base_rev, detached_buf, commit_slot_gen) = {
                let mut guard = self.write_session(session_id)?;
                let s = &mut *guard;
                s.evict_expired_streams(now);
                if s.committing_stream_slots.contains(&slot_key) {
                    return Err(format!(
                        "Stream `{sid_key}` already has a commit in flight."
                    ));
                }
                // M32 (`P1-09`): Enforce slot-kind exclusion on commit admission too so a
                // whole-file commit with a nonempty chunk can NEVER run on an active slice slot!
                let has_incompatible_slice = s.streaming_pc_buffers.keys().any(|k| {
                    matches!(
                        k,
                        crate::sessions::StreamBufferKey::Slice { actor_id, stream_id, .. }
                            if actor_id == &actor.id && stream_id == &sid_key
                    )
                });
                if has_incompatible_slice {
                    return Err(format!(
                        "Stream `{sid_key}` is already active as a component-slice preview and cannot commit as a whole-file stream."
                    ));
                }
                let buffered = s
                    .streaming_pc_buffers
                    .get(&buf_key)
                    .filter(|b| now.saturating_sub(b.updated_at_ms) <= STREAM_IDLE_TTL_MS);
                if let Some(existing) = buffered {
                    if existing.path != clean {
                        return Err(format!(
                            "Stream `{sid_key}` is bound to `{}` and cannot commit to `{clean}`.",
                            existing.path
                        ));
                    }
                }
                let buffered_base = buffered.and_then(|b| b.base_rev);
                // M28 (`P0-07`): Reject empty-chunk commit when no matching live buffer exists
                // (e.g. expired by TTL or already committed) instead of publishing an empty file!
                let content = if chunk.is_empty() {
                    let Some(existing) = buffered else {
                        return Err(format!(
                            "Cannot commit empty chunk for stream `{sid_key}`: no active stream buffer exists (expired or already committed)."
                        ));
                    };
                    existing.content.clone()
                } else {
                    chunk.to_string()
                };
                s.committing_stream_slots.insert(slot_key.clone());
                let cgen = s.stream_slot_gens.get(&slot_key).copied().unwrap_or(0);
                let detached = s.streaming_pc_buffers.remove(&buf_key);
                (content, base_rev.or(buffered_base), detached, cgen)
            };
            let policy = if effective_base_rev.is_some() {
                ConflictPolicy::RejectOnConflict
            } else {
                ConflictPolicy::LastWriteWins
            };
            let outcome = match self.write_pc_file_reconciled_typed(
                session_id,
                &typed_rel,
                &final_content,
                actor,
                effective_base_rev,
                policy,
            ) {
                Ok(o) => {
                    if let Some(mut s) = self.try_write_session(session_id) {
                        s.committing_stream_slots.remove(&slot_key);
                        let g = s.stream_slot_gens.entry(slot_key.clone()).or_insert(0);
                        *g = g.saturating_add(1);
                        s.prune_idle_stream_slots(now_epoch_ms());
                        if s.streaming_pc_buffers.is_empty() {
                            s.clear_live_html_cache();
                        }
                    }
                    o
                }
                Err(err) => {
                    if let Some(mut s) = self.try_write_session(session_id) {
                        s.committing_stream_slots.remove(&slot_key);
                        if let Some(prev_buf) = detached_buf {
                            let cur_gen = s.stream_slot_gens.get(&slot_key).copied().unwrap_or(0);
                            let has_slot_buf = s.streaming_pc_buffers.keys().any(|k| {
                                k.actor_id() == slot_key.0 && k.stream_id() == slot_key.1
                            });
                            if cur_gen == commit_slot_gen && !has_slot_buf {
                                s.streaming_pc_buffers.insert(buf_key, prev_buf);
                            }
                        }
                    }
                    return Err(err);
                }
            };
            let patch_count: usize = outcome
                .html_patches_by_canvas
                .values()
                .map(Vec::len)
                .sum();
            let rev = outcome
                .snapshot
                .get("rev")
                .and_then(Value::as_u64)
                .unwrap_or(0);
            let mut resp = json!({
                "ok": true,
                "mode": "commit",
                "streamId": sid_key,
                "path": clean,
                "applied": true,
                "rev": rev,
                "hotReloaded": outcome.hot_reloaded,
                "patchCount": patch_count,
                "diagnostics": outcome.diagnostics,
                "htmlPatchesByCanvas": outcome.html_patches_by_canvas,
                "mountedArtifactsUpdated": outcome.mounted_artifacts_updated,
                "refactorSuggestions": outcome.refactor_suggestions,
            });
            if include_snapshot {
                resp["snapshot"] = outcome.snapshot;
            }
            return Ok(resp);
        }

        if mode == "abort" {
            self.abort_pc_stream_atomic(session_id, clean, &actor.id, &sid_key, None)?;
            return Ok(json!({ "ok": true, "mode": "abort", "streamId": sid_key, "path": clean }));
        }

        // Streaming ephemeral update ("replace" or "append")
        let (rev, applied, recovered, patch_count, hot_reloaded, diagnostics, emit_payload, stored_gen) = {
            let mut guard = self.write_session(session_id)?;
            let s = &mut *guard;
            let now = now_epoch_ms();
            s.evict_expired_streams(now);
            // M31 (`P1-03`): Reject reusing a stream slot while its commit is in flight!
            if s.committing_stream_slots.contains(&slot_key) {
                return Err(format!(
                    "Stream `{sid_key}` currently has a commit in flight and cannot accept new preview chunks."
                ));
            }
            // M30 (`P1-03`): Reject reusing an active component-slice stream ID for whole-file streaming!
            let has_incompatible_slice = s.streaming_pc_buffers.keys().any(|k| {
                matches!(
                    k,
                    crate::sessions::StreamBufferKey::Slice { actor_id, stream_id, .. }
                        if actor_id == &actor.id && stream_id == &sid_key
                )
            });
            if has_incompatible_slice {
                return Err(format!(
                    "Stream `{sid_key}` is already active as a component-slice preview and cannot be reused for whole-file streaming."
                ));
            }
            {
                s.prune_idle_stream_slots(now);
                let g = s.stream_slot_gens.entry(slot_key.clone()).or_insert(0);
                *g = g.saturating_add(1);
            }
            let (buf, stored_gen) = match mode {
                "append" => {
                    if let Some(existing) = s.streaming_pc_buffers.get(&buf_key) {
                        if existing.path != clean {
                            return Err(format!(
                                "Stream `{sid_key}` is already bound to `{}` and cannot append to `{clean}`.",
                                existing.path
                            ));
                        }
                    }
                    let entry = s
                        .streaming_pc_buffers
                        .entry(buf_key.clone())
                        .or_insert_with(|| StreamPcBuffer {
                            stream_id: sid_key.clone(),
                            path: clean.to_string(),
                            component_name: None,
                            actor_id: actor.id.clone(),
                            base_rev,
                            content: s
                                .workspace
                                .read_text(&format!("pc/{clean}"))
                                .unwrap_or_default(),
                            parsed: None,
                            updated_at_ms: now,
                            generation: crate::sessions::next_stream_buffer_generation(),
                        });
                    entry.content.push_str(chunk);
                    entry.updated_at_ms = now;
                    entry.generation = crate::sessions::next_stream_buffer_generation();
                    (entry.content.clone(), entry.generation)
                }
                _ => {
                    if let Some(existing) = s.streaming_pc_buffers.get(&buf_key) {
                        if existing.path != clean {
                            return Err(format!(
                                "Stream `{sid_key}` is already bound to `{}` and cannot write to `{clean}`.",
                                existing.path
                            ));
                        }
                    }
                    let prev_base = s
                        .streaming_pc_buffers
                        .get(&buf_key)
                        .and_then(|b| b.base_rev);
                    let new_gen = crate::sessions::next_stream_buffer_generation();
                    s.streaming_pc_buffers.insert(
                        buf_key.clone(),
                        StreamPcBuffer {
                            stream_id: sid_key.clone(),
                            path: clean.to_string(),
                            component_name: None,
                            actor_id: actor.id.clone(),
                            base_rev: base_rev.or(prev_base),
                            content: chunk.to_string(),
                            parsed: None,
                            updated_at_ms: now,
                            generation: new_gen,
                        },
                    );
                    (chunk.to_string(), new_gen)
                }
            };

            let (parsed_doc, recovered) = match paperclip::parse_document_streaming(&buf, clean) {
                Ok(pair) => pair,
                Err(err) => {
                    return Ok(json!({
                        "ok": true,
                        "mode": mode,
                        "path": clean,
                        "generation": stored_gen,
                        "applied": false,
                        "keepingLastGood": true,
                        "bytes": buf.len(),
                        "diagnostics": [
                            {
                                "severity": "error",
                                "altitude": "syntax",
                                "file": clean,
                                "line": err.span.line,
                                "col": err.span.col,
                                "code": "pc.syntax_error",
                                "message": err.message,
                            }
                        ],
                    }));
                }
            };

            // Cache the parsed Document directly on the stream buffer so we NEVER re-parse or
            // re-serialize it downstream!
            if let Some(entry) = s.streaming_pc_buffers.get_mut(&buf_key) {
                entry.parsed = Some(parsed_doc.clone());
            }

            let target = parsed_doc.effective_target().to_string();
            let (patch_count, hot_reloaded, diagnostics, payload) = self
                .render_streaming_overlay_locked(
                    s,
                    clean,
                    &target,
                    recovered,
                    fast_preview,
                    now,
                    Some(&sid_key),
                    None,
                );
            (
                s.rev,
                true,
                recovered,
                patch_count,
                hot_reloaded,
                diagnostics,
                payload,
                stored_gen,
            )
        };

        if !fast_preview || hot_reloaded {
            self.emit_ephemeral(session_id, "pc_updated", rev, emit_payload);
        }
        Ok(json!({
            "ok": true,
            "mode": mode,
            "path": clean,
            "generation": stored_gen,
            "applied": applied,
            "recovered": recovered,
            "patchCount": patch_count,
            "diagnostics": diagnostics,
        }))
    }

    /// M30 (`P1-01`): Single write-guarded atomic stream abort combining generation/path check,
    /// removal, and overlay/restoration patch computation in ONE critical section (zero TOCTOU).
    fn abort_pc_stream_atomic(
        &self,
        session_id: &str,
        clean: &str,
        actor_id: &str,
        sid_key: &str,
        expected_generation: Option<u64>,
    ) -> Result<bool, String> {
        let maybe_emit = {
            let mut guard = self.write_session(session_id)?;
            let s = &mut *guard;
            // M32 (`P1-10`): Do not falsely acknowledge cancellation while a commit on this slot
            // is already in flight and may still publish!
            let abort_slot_key = (actor_id.to_string(), sid_key.to_string());
            if s.committing_stream_slots.contains(&abort_slot_key) {
                return Err(format!(
                    "Stream `{sid_key}` already has a commit in flight and cannot be aborted."
                ));
            }
            let matching_keys: Vec<crate::sessions::StreamBufferKey> = s
                .streaming_pc_buffers
                .keys()
                .filter(|k| k.actor_id() == actor_id && k.stream_id() == sid_key)
                .cloned()
                .collect();
            let now = now_epoch_ms();
            if let Some(exp_gen) = expected_generation {
                let gen_keys: Vec<crate::sessions::StreamBufferKey> = matching_keys
                    .into_iter()
                    .filter(|k| {
                        s.streaming_pc_buffers
                            .get(k)
                            .is_some_and(|b| b.generation == exp_gen && b.path == clean)
                    })
                    .collect();
                if gen_keys.is_empty() {
                    s.prune_idle_stream_slots(now);
                    return Ok(false);
                }
                for k in gen_keys {
                    s.streaming_pc_buffers.remove(&k);
                }
                let g = s
                    .stream_slot_gens
                    .entry((actor_id.to_string(), sid_key.to_string()))
                    .or_insert(0);
                *g = g.saturating_add(1);
            } else {
                // M33 (`P2-01`): Never allocate a `stream_slot_gens` record when aborting a
                // nonexistent slot! Prune idle slots and return cleanly without mutating gens.
                if matching_keys.is_empty() {
                    s.prune_idle_stream_slots(now);
                    return Ok(false);
                }
                for k in &matching_keys {
                    if let Some(existing) = s.streaming_pc_buffers.get(k) {
                        if existing.path != clean {
                            return Err(format!(
                                "Stream `{sid_key}` is bound to `{}` and cannot be aborted via `{clean}`.",
                                existing.path
                            ));
                        }
                    }
                }
                for k in matching_keys {
                    s.streaming_pc_buffers.remove(&k);
                }
                let g = s
                    .stream_slot_gens
                    .entry((actor_id.to_string(), sid_key.to_string()))
                    .or_insert(0);
                *g = g.saturating_add(1);
            }
            s.prune_idle_stream_slots(now);

            if !s.streaming_pc_buffers.is_empty() {
                let (_, _, _, mut payload) = self.render_streaming_overlay_locked(
                    s,
                    clean,
                    "html",
                    false,
                    true,
                    now,
                    Some(sid_key),
                    None,
                );
                if let Some(obj) = payload.as_object_mut() {
                    obj.insert("aborted".into(), json!(true));
                }
                Some((s.rev, payload))
            } else {
                let mut revert_patches_by_canvas: BTreeMap<String, Vec<paperclip_html::HtmlPatch>> =
                    BTreeMap::new();
                let mut first_revert_patches: Option<Vec<paperclip_html::HtmlPatch>> = None;
                if let Some(live_cache) = s
                    .live_html_cache
                    .get_mut(crate::projection::PUBLIC_AUDIENCE_KEY)
                {
                    for (canvas, committed_out) in &s.html_cache {
                        if let Some(ephemeral_out) = live_cache.get(canvas) {
                            let patches =
                                paperclip_html::diff_html(ephemeral_out, committed_out);
                            if !patches.is_empty() {
                                if first_revert_patches.is_none() {
                                    first_revert_patches = Some(patches.clone());
                                }
                                revert_patches_by_canvas.insert(canvas.clone(), patches);
                            }
                        }
                    }
                }
                s.clear_live_html_cache();
                let mut revert_artifacts = BTreeMap::new();
                for key in s
                    .mount_index
                    .affected_artifact_keys_for_files(&[clean.to_string()])
                {
                    if let Some(committed) = s.mount_index.artifacts.get(&key) {
                        revert_artifacts.insert(key, committed.clone());
                    }
                }
                let payload =
                    if !revert_patches_by_canvas.is_empty() || !revert_artifacts.is_empty() {
                        json!({
                            "path": clean,
                            "aborted": true,
                            "hotReloaded": true,
                            "htmlPatches": first_revert_patches,
                            "htmlPatchesByCanvas": revert_patches_by_canvas,
                            "mountedArtifactsUpdated": revert_artifacts,
                            "rev": s.rev,
                        })
                    } else {
                        let report = s.run_reactors(
                            &self.reactors,
                            &[format!("pc/{clean}")],
                            WorkspaceChangeReason::Restore,
                        );
                        report
                            .events
                            .into_iter()
                            .find(|e| e.event_type == "pc_updated")
                            .map(|e| e.payload)
                            .unwrap_or_else(|| json!({ "path": clean, "aborted": true }))
                    };
                Some((s.rev, payload))
            }
        };
        if let Some((rev, payload)) = maybe_emit {
            self.emit(session_id, "pc_updated", rev, payload);
        }
        Ok(true)
    }

    /// M29/M30 (`P1-01`, `P2-02`): Atomic generation-fenced stream abort for WebSocket disconnect
    /// cleanup so an older same-actor connection closing can NEVER abort a newer connection's live
    /// stream buffer (compare, remove, and restore all run under ONE write guard).
    pub fn abort_pc_stream_if_generation(
        &self,
        session_id: &str,
        path: &str,
        actor: Actor,
        stream_id: &str,
        expected_generation: u64,
    ) -> Result<bool, String> {
        let clean = self.normalize_session_pc_rel(session_id, path);
        if clean.is_empty() || clean.contains("..") {
            return Err(format!("Invalid .pc path \"{path}\"."));
        }
        self.abort_pc_stream_atomic(
            session_id,
            &clean,
            &actor.id,
            stream_id,
            Some(expected_generation),
        )
    }

    /// Shared zero-duplication streaming preview renderer for both whole-file (`stream_pc_chunk`)
    /// and component-scoped per-slice (`stream_ui_slice_preview`) overlays.
    #[allow(clippy::too_many_arguments)]
    pub(in crate::sessions) fn render_streaming_overlay_locked(
        &self,
        s: &mut Session,
        clean: &str,
        target: &str,
        recovered: bool,
        fast_preview: bool,
        now: u64,
        stream_id: Option<&str>,
        component_name: Option<&str>,
    ) -> (usize, bool, Vec<paperclip::Diagnostic>, Value) {
        let ws_files = s.workspace.text_map_under("pc/");
        let mem = SessionPcLoader::for_session(s, &ws_files, self.allowed_roots());
        let overlays = s.active_streaming_overlays(now);

        let engine_files = s.workspace.text_map_under("engines/");
        let diagnostics = if fast_preview {
            Vec::new()
        } else {
            let reg = session_engine_registry(&engine_files);
            paperclip::PcGraph::load_cached_with_overlays(
                clean,
                &mem,
                s.pc_ast_cache.get_mut(),
                &overlays,
            )
            .map(|g| paperclip::validate_graph(&g, &reg.schema_registry()))
            .unwrap_or_default()
        };

        // Scope streaming lowering strictly to actively viewed HTML canvases across connected
        // clients (multi-window safe) so off-screen sibling `.pc` pages are never re-lowered at
        // 25fps while AI streams! When no clients have reported presence (e.g. headless tests),
        // also include `clean` if it is itself an HTML document.
        let mut candidate_html_entries = s.active_viewed_html_canvases(now);
        let has_live_viewers = !s.unified_presence_list(now).is_empty();
        if target == "html"
            && (!has_live_viewers || candidate_html_entries.is_empty())
            && !candidate_html_entries.iter().any(|p| p == clean)
        {
            candidate_html_entries.push(clean.to_string());
        }
        let mut html_entries = s.pc_ast_cache.get_mut().affected_entries_with_overlays(
            &[clean.to_string()],
            &candidate_html_entries,
            &mem,
            &overlays,
        );
        for canvas in s
            .mount_index
            .affected_canvases_for_files(&[clean.to_string()])
        {
            if candidate_html_entries.contains(&canvas) && !html_entries.contains(&canvas) {
                html_entries.push(canvas);
            }
        }

        // Seed audience-partitioned `live_html_cache` lazily from committed `s.html_cache` so
        // streaming never contaminates the committed baseline or other audiences!
        let live_cache = s
            .live_html_cache
            .entry(crate::projection::PUBLIC_AUDIENCE_KEY.to_string())
            .or_insert_with(|| s.html_cache.clone());
        let batch = crate::workspace_reactors::lower_and_diff_html_entries_with_overlays(
            &mem,
            &html_entries,
            live_cache,
            s.pc_ast_cache.get_mut(),
            &overlays,
        );
        let workspace_pc_files = s.workspace.text_map_under("pc/");
        let mounted_artifacts_updated =
            crate::workspace_reactors::compile_mounted_artifacts_for_canvases(
                &mem,
                &html_entries,
                &[clean.to_string()],
                s.pc_ast_cache.get_mut(),
                &overlays,
                &engine_files,
                &workspace_pc_files,
                s.project_root.as_deref(),
                None,
            );

        let hot_reloaded = !batch.html_outputs_by_canvas.is_empty()
            || !batch.html_patches_by_canvas.is_empty()
            || !mounted_artifacts_updated.is_empty();
        let mut payload = json!({
            "path": clean,
            "target": target,
            "streaming": true,
            "recovered": recovered,
            "hotReloaded": hot_reloaded,
            "htmlOutput": batch.html_output,
            "htmlOutputsByCanvas": batch.html_outputs_by_canvas,
            "htmlPatches": if batch.html_patches_by_canvas.is_empty() {
                batch.html_patches
            } else {
                None
            },
            "htmlPatchesByCanvas": batch.html_patches_by_canvas,
            "mountedArtifactsUpdated": mounted_artifacts_updated,
            "liveEnvelopes": batch.live_envelopes,
            "rev": s.rev,
        });
        if let Some(sid) = stream_id {
            payload["streamId"] = json!(sid);
        }
        if let Some(cname) = component_name {
            payload["componentName"] = json!(cname);
        }
        if !fast_preview {
            payload["diagnostics"] = json!(diagnostics);
        }
        (batch.total_patches, hot_reloaded, diagnostics, payload)
    }
}

#[cfg(test)]
mod m33_stream_gen_tests {
    use super::*;

    #[test]
    fn m33_p2_01_stream_slot_gens_bounded_across_aborts_and_expiry() {
        let store = SessionStore::new(
            crate::designer::LlmDesignerProvider::from_env(),
            crate::vision::AutoVisionProvider::from_env(),
            false,
        );
        let (sid, _, _) = store.open_session(OpenSessionInput::default()).unwrap();
        let actor = Actor::from_origin("ai:streamer");

        // 300 unique aborts on nonexistent slots MUST allocate 0 generation entries!
        for i in 0..300 {
            let slot = format!("ghost-{i}");
            let _ = store
                .stream_pc_chunk_with_options(
                    &sid,
                    "card.pc",
                    "abort",
                    "",
                    actor.clone(),
                    Some(&slot),
                    None,
                    false,
                )
                .unwrap();
        }
        {
            let guard = store.read_session(&sid).unwrap();
            assert_eq!(
                guard.stream_slot_gens.len(),
                0,
                "M33 P2-01: aborting nonexistent slots must allocate 0 stream_slot_gens!"
            );
        }

        // Create 260 live preview buffers, then expire them via `evict_expired_streams` ->
        // `stream_slot_gens` MUST be pruned cleanly to 0!
        for i in 0..260 {
            let slot = format!("preview-{i}");
            let _ = store
                .stream_pc_chunk_with_options(
                    &sid,
                    "card.pc",
                    "replace",
                    "target html\npublic component Card { render div { text \"hi\" } }\n",
                    actor.clone(),
                    Some(&slot),
                    None,
                    false,
                )
                .unwrap();
        }
        {
            let mut guard = store.write_session(&sid).unwrap();
            assert!(guard.stream_slot_gens.len() > 256);
            guard.evict_expired_streams(now_epoch_ms().saturating_add(STREAM_IDLE_TTL_MS + 10_000));
            assert_eq!(
                guard.stream_slot_gens.len(),
                0,
                "M33 P2-01: TTL expiry must prune idle stream_slot_gens!"
            );
        }

        // M34 (`P2-05`): `clear_streaming_preview` MUST remove the cleared slot's generation entry!
        let _ = store
            .stream_pc_chunk_with_options(
                &sid,
                "card.pc",
                "replace",
                "target html\npublic component Card { render div { text \"cleared\" } }\n",
                actor.clone(),
                Some("clear-me"),
                None,
                false,
            )
            .unwrap();
        assert_eq!(store.read_session(&sid).unwrap().stream_slot_gens.len(), 1);
        store.clear_streaming_preview(&sid, &actor.id, "clear-me");
        assert_eq!(
            store.read_session(&sid).unwrap().stream_slot_gens.len(),
            0,
            "M34 P2-05: clear_streaming_preview must prune cleared slot's stream_slot_gens!"
        );
    }
}

