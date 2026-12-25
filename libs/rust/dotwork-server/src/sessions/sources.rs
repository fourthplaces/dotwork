use super::*;

impl SessionStore {
    /// Ingest 1 or more raw attachments (images, videos, SVGs, `.pc`, audio, notes) into the
    /// session's immutable `sources/`, regenerate `pc/theme.pc`, and return style suggestions.
    pub fn ingest_attachments(
        &self,
        session_id: &str,
        inputs: Vec<AttachmentInput>,
        author: &str,
    ) -> Result<(Vec<ProjectSourceItem>, StyleSuggestionSet, Value), String> {
        self.ingest_attachments_with_replace(session_id, inputs, author, false)
    }

    pub fn ingest_attachments_with_replace(
        &self,
        session_id: &str,
        inputs: Vec<AttachmentInput>,
        author: &str,
        replace: bool,
    ) -> Result<(Vec<ProjectSourceItem>, StyleSuggestionSet, Value), String> {
        let mut ingested = Vec::with_capacity(inputs.len());
        for inp in inputs {
            if let Some(ref disk_path) = inp.disk_path {
                self.check_path_allowed(disk_path)?;
            }
            ingested.push(ingest::ingest_attachment(inp)?);
        }

        let allowed_roots = self.allowed_roots();
        let (added_items, suggestions, rev, snap, durability_warning) = {
            let mut guard = self.write_session(session_id)?;
            let s = &mut *guard;
            let held_persist_lock = if let Some(root) =
                s.draft_persist_anchor().map(std::path::Path::to_path_buf)
            {
                let dir = super::live_draft::live_draft_persist_dir(&root);
                Some(crate::history_engine::persist::acquire_persist_lock(&dir)?)
            } else {
                None
            };
            let prev_meta = s.workspace.meta().clone();
            let prev_sources = s.sources.clone();
            let prev_pc_entries = s.pc_entries.clone();
            // P1-10 + M26 (`P0-9`): Capture ALL existing `sources/*` AND `preview.png` paths that
            // `replace == true` would remove BEFORE mutating anything, so active FieldLocks protect
            // both implicitly removed sources AND `preview.png`, and execute the clear inside the
            // beat transaction via `tx.replace_sources = true` for exact `HistoryOp::Delete` replay!
            let implicitly_removed_source_paths: Vec<String> = if replace {
                s.workspace
                    .history()
                    .live_view()
                    .tree_snapshot()
                    .docs
                    .keys()
                    .filter(|p| p.starts_with("sources/") || p.as_str() == "preview.png")
                    .cloned()
                    .collect()
            } else {
                Vec::new()
            };
            let prev_history_for_replace: Option<crate::history_engine::GraphHistoryStore> = None;
            if replace {
                s.sources.clear();
            }
            let mut added = Vec::new();
            let mut tx = WorkspaceTransaction::new(author, "user", "Attach sources");
            // Keep `record_history = false` so dropping reference media never pollutes the user's
            // artistic Undo cursor; `GraphHistoryStore::commit_tx` still converges `refs["main"]`
            // with `live_view()` (protecting Take LCAs) and we flush changed `.pc` files to disk.
            tx.record_history = false;
            tx.replace_sources = replace;
            let mut staged_preview_png = !replace && s.authored_preview_png().is_some();
            for item in ingested {
                if let Some(existing) = s.sources.iter().find(|e| e.sha256 == item.item.sha256) {
                    added.push(existing.clone());
                    continue;
                }
                for (k, v) in item.files {
                    tx.ops.push(DocOp::PutBlob {
                        path: format!("sources/{k}"),
                        bytes: v,
                        media_type: None,
                        retention: Some(RetentionPolicy::ImmutableSource),
                    });
                }
                if !staged_preview_png {
                    if let Some(prev) = item.preview_png {
                        staged_preview_png = true;
                        tx.ops.push(DocOp::PutBlob {
                            path: "preview.png".to_string(),
                            bytes: prev,
                            media_type: Some("image/png".to_string()),
                            retention: Some(RetentionPolicy::Versioned),
                        });
                    }
                }
                if let Some((pc_name, pc_text)) = item.pc_file {
                    let target = paperclip::parse_document(&pc_text, &pc_name)
                        .map(|d| d.effective_target().to_string())
                        .unwrap_or_else(|_| "any".to_string());
                    let id = Path::new(&pc_name)
                        .file_stem()
                        .and_then(OsStr::to_str)
                        .unwrap_or("imported")
                        .to_string();
                    tx.ops.push(DocOp::PutText {
                        path: format!("pc/{pc_name}"),
                        content: pc_text,
                        media_type: None,
                        retention: Some(RetentionPolicy::Versioned),
                    });
                    if !s.pc_entries.iter().any(|e| e.path == pc_name) {
                        s.pc_entries.push(PcEntrypoint {
                            id: id.clone(),
                            path: pc_name,
                            target,
                            label: id,
                            active: false,
                        });
                    }
                }
                added.push(item.item.clone());
                s.sources.push(item.item);
            }

            // Refresh shared pc/theme.pc from all attached media palettes
            let theme_pc = ingest::build_theme_pc(&s.title, &s.sources);
            tx.ops.push(DocOp::PutText {
                path: "pc/theme.pc".to_string(),
                content: theme_pc,
                media_type: None,
                retention: Some(RetentionPolicy::Versioned),
            });
            if !s.pc_entries.iter().any(|e| e.path == "theme.pc") {
                s.pc_entries.insert(
                    0,
                    PcEntrypoint {
                        id: "theme".to_string(),
                        path: "theme.pc".to_string(),
                        target: "any".to_string(),
                        label: "Theme Tokens".to_string(),
                        active: false,
                    },
                );
            }
            tx.next_meta = Some(s.capture_meta());
            // P1.6 + P1-10: Enforce active reconciler FieldLock(s) across BOTH new ops AND
            // implicitly removed `sources/*` documents BEFORE mutating history or disk!
            {
                let mut all_tx_paths: Vec<String> = tx
                    .ops
                    .iter()
                    .flat_map(|op| match op {
                        DocOp::PutText { path, .. }
                        | DocOp::PutBlob { path, .. }
                        | DocOp::PatchText { path, .. }
                        | DocOp::Delete { path } => crate::workspace_store::normalize_doc_path(path)
                            .ok()
                            .into_iter()
                            .collect::<Vec<_>>(),
                        DocOp::Move { from, to } => crate::workspace_store::normalize_doc_path(from)
                            .ok()
                            .into_iter()
                            .chain(crate::workspace_store::normalize_doc_path(to).ok())
                            .collect::<Vec<_>>(),
                    })
                    .collect();
                for removed in &implicitly_removed_source_paths {
                    if !all_tx_paths.contains(removed) {
                        all_tx_paths.push(removed.clone());
                    }
                }
                // C7 (`P1-06`): Enforce BOTH foreign FieldLocks AND active FieldLeases across all
                // document paths AND induced metadata paths BEFORE mutating history or disk!
                let mut auth_fps: Vec<FieldPath> = all_tx_paths
                    .iter()
                    .map(|p| FieldPath::from_workspace_path(p))
                    .collect();
                if let Some(ref next_meta) = tx.next_meta {
                    for mp in crate::history_engine::compose::collect_meta_changed_field_paths(
                        &prev_meta, next_meta,
                    ) {
                        let fp = FieldPath::parse(&mp);
                        if !auth_fps.contains(&fp) {
                            auth_fps.push(fp);
                        }
                    }
                }
                if let Err(err) = s
                    .reconciler
                    .check_paths_authorized(author, None, &auth_fps, now_epoch_ms())
                {
                    if let Some(orig_hist) = prev_history_for_replace {
                        *s.workspace.history_mut() = orig_hist;
                    }
                    s.sources = prev_sources;
                    s.pc_entries = prev_pc_entries;
                    return Err(format!("Attachment ingest blocked by lock or lease: {err}"));
                }
            }
            // P0-4: Verify prior disk freshness of ALL `.pc` files targeted by attachment ingest
            // under `acquire_persist_lock` BEFORE mutating `s.workspace`!
            let pc_tx_paths: Vec<String> = tx
                .ops
                .iter()
                .filter_map(|op| match op {
                    DocOp::PutText { path, .. }
                    | DocOp::PutBlob { path, .. }
                    | DocOp::PatchText { path, .. }
                    | DocOp::Delete { path } => crate::workspace_store::normalize_doc_path(path)
                        .ok()
                        .filter(|p| p.starts_with("pc/")),
                    DocOp::Move { to, .. } => crate::workspace_store::normalize_doc_path(to)
                        .ok()
                        .filter(|p| p.starts_with("pc/")),
                })
                .collect();
            let verified_prior_fps = if !s.is_archive_session() && !pc_tx_paths.is_empty() {
                let pre_fps: BTreeMap<String, String> = pc_tx_paths
                    .iter()
                    .filter_map(|p| s.observed_pc_disk_fp(p).map(|fp| (p.clone(), fp)))
                    .collect();
                match super::live_draft::verify_disk_matches_snapshot_fps(s, &pc_tx_paths, &pre_fps) {
                    Ok(fps) => Some(fps),
                    Err(err) => {
                        if let Some(orig_hist) = prev_history_for_replace {
                            *s.workspace.history_mut() = orig_hist;
                        }
                        s.sources = prev_sources;
                        s.pc_entries = prev_pc_entries;
                        return Err(format!("Attachment ingest blocked by newer disk edits: {err}"));
                    }
                }
            } else {
                None
            };
            let prev_rev = s.workspace.history().rev();
            let prev_undo = s.workspace.history().undo_snapshot();
            let prev_html_cache = s.html_cache.clone();
            let prev_live_html_cache = s.live_html_cache.clone();
            let prev_mount_index = s.mount_index.clone();
            let prev_engine = s.engine.clone();
            let prev_designs = s.designs.clone();
            let pre_mutation_tree_sha = s.workspace.history().live_tree_sha256().to_string();
            s.workspace.history_mut().begin_deferred_compaction();
            let commit = match s.workspace.commit(tx) {
                Ok(c) => c,
                Err(err) => {
                    if let Some(orig_hist) = prev_history_for_replace {
                        *s.workspace.history_mut() = orig_hist;
                    } else {
                        s.maybe_auto_compact_and_prune();
                    }
                    s.sources = prev_sources;
                    s.pc_entries = prev_pc_entries;
                    return Err(err);
                }
            };
            s.rev = s.workspace.rev();
            // C7 (`P1-06`): Run candidate reactors + authorize induced metadata/derived docs
            // BEFORE host disk write, rolling back cleanly on conflict!
            let (_attach_report, derived_doc_paths) =
                match s.run_candidate_reactors_and_authorize_with_derived(
                    &self.reactors,
                    &commit.changed_paths,
                    WorkspaceChangeReason::Commit,
                    &prev_meta,
                    Some(author),
                    None,
                    true,
                ) {
                    Ok(pair) => pair,
                    Err(err) => {
                        if let Some(orig_hist) = prev_history_for_replace {
                            *s.workspace.history_mut() = orig_hist;
                        } else {
                            let _ = s
                                .workspace
                                .history_mut()
                                .rollback_failed_commit_with_undo(prev_rev, prev_undo);
                        }
                        s.sources = prev_sources;
                        s.pc_entries = prev_pc_entries;
                        s.html_cache = prev_html_cache;
                        s.live_html_cache = prev_live_html_cache;
                        s.mount_index = prev_mount_index;
                        s.pc_ast_cache.get_mut().clear();
                        s.engine = prev_engine;
                        s.designs = prev_designs;
                        s.rev = prev_rev;
                        let next_meta = s.workspace.meta().clone();
                        s.apply_meta(&next_meta);
                        s.maybe_auto_compact_and_prune();
                        return Err(err);
                    }
                };
            let durability_warning = match s.persist_changed_workspace_pc_to_disk_checked(
                &commit.changed_paths,
                &allowed_roots,
                verified_prior_fps.as_ref(),
                &pre_mutation_tree_sha,
                Some(&prev_meta),
                held_persist_lock.as_ref(),
            ) {
                Ok((_, warn)) => warn,
                Err(err) => {
                    if let Some(orig_hist) = prev_history_for_replace {
                        *s.workspace.history_mut() = orig_hist;
                    } else {
                        let _ = s
                            .workspace
                            .history_mut()
                            .rollback_failed_commit_with_undo(prev_rev, prev_undo);
                    }
                    let next_meta = s.workspace.meta().clone();
                    s.apply_meta(&next_meta);
                    s.sources = prev_sources;
                    s.pc_entries = prev_pc_entries;
                    s.html_cache = prev_html_cache;
                    s.live_html_cache = prev_live_html_cache;
                    s.mount_index = prev_mount_index;
                    s.pc_ast_cache.get_mut().clear();
                    s.engine = prev_engine;
                    s.designs = prev_designs;
                    s.rev = prev_rev;
                    return Err(format!("Attachment ingest failed to persist `.pc` files: {err}"));
                }
            };
            s.maybe_auto_compact_and_prune();
            s.rev = s.workspace.rev();
            if commit.mutated {
                let mut all_pub_paths = commit.changed_paths.clone();
                for dp in derived_doc_paths {
                    if !all_pub_paths.contains(&dp) {
                        all_pub_paths.push(dp);
                    }
                }
                let meta_paths = crate::history_engine::compose::collect_meta_changed_field_paths(
                    &prev_meta,
                    s.workspace.meta(),
                );
                s.record_workspace_publication(
                    s.rev,
                    author,
                    "Attached sources",
                    &all_pub_paths,
                    &meta_paths,
                );
            }

            let suggestions = ingest::suggest_styles_for_sources(&s.sources);

            if !added.is_empty() {
                let names: Vec<String> = added.iter().map(|a| a.filename.clone()).collect();
                let source_ids: Vec<String> = added.iter().map(|a| a.id.clone()).collect();
                let msg = ConversationMessage {
                    id: format!("msg-{}", now_epoch_ms()),
                    at_ms: now_epoch_ms(),
                    role: "user".to_string(),
                    author: author.to_string(),
                    text: format!(
                        "Attached {} source(s): {}",
                        added.len(),
                        names.join(", ")
                    ),
                    source_ids,
                    pc_files_touched: vec!["theme.pc".to_string()],
                    rev: Some(s.rev),
                    style_id: None,
                    quick_replies: Vec::new(),
                };
                s.record_room_legacy_message(MAIN_THREAD_ID, msg);
            }

            (added, suggestions, s.rev, s.snapshot_json(), durability_warning)
        };

        if let Some(warn) = durability_warning {
            self.emit(
                session_id,
                "durability_warning",
                rev,
                json!({ "warning": warn, "source": "add_source_attachments" }),
            );
        }

        self.emit(
            session_id,
            "sources_updated",
            rev,
            json!({
                "addedCount": added_items.len(),
                "styleSuggestions": suggestions,
                "rev": rev,
            }),
        );
        Ok((added_items, suggestions, snap))
    }

    /// Update the artistic role (`subject`, `style-ref`, `motion-ref`, `palette-ref`, `audio`, `note`)
    /// of an ingested source attachment.
    pub fn set_source_role(
        &self,
        session_id: &str,
        source_id: &str,
        role: SourceRole,
    ) -> Result<Value, String> {
        let (rev, snap) = {
            let mut guard = self.write_session(session_id)?;
            let s = &mut *guard;
            let item = s
                .sources
                .iter_mut()
                .find(|src| src.id == source_id)
                .ok_or_else(|| format!("Source \"{source_id}\" not found."))?;
            item.role = role;
            s.rev += 1;
            (s.rev, s.snapshot_json())
        };
        self.emit(
            session_id,
            "sources_updated",
            rev,
            json!({ "sourceId": source_id, "role": role, "rev": rev }),
        );
        Ok(snap)
    }

    /// Read a raw or derived file under `sources/` (e.g. `derived/src-1234-thumb.png`).
    pub fn get_source_file(
        &self,
        session_id: &str,
        rel_path: &str,
    ) -> Result<Option<Vec<u8>>, String> {
        let guard = self.read_session(session_id)?;
        let s = &*guard;
        let clean = rel_path.trim_start_matches('/').trim_start_matches("sources/");
        Ok(s.workspace
            .read_bytes(&format!("sources/{clean}"))
            .map(|b| b.to_vec()))
    }

    /// Return all ingested sources, style suggestions, and embedded/derived file bytes.
    pub fn list_sources(&self, session_id: &str) -> Result<ProjectSourcesListing, String> {
        let guard = self.read_session(session_id)?;
        let s = &*guard;
        let suggestions = ingest::suggest_styles_for_sources(&s.sources);
        Ok(ProjectSourcesListing {
            sources: s.sources.clone(),
            suggestions,
            files: s.workspace.bytes_map_under("sources/"),
        })
    }

    /// List all documents currently stored in the session's unified [`WorkspaceDocumentStore`].
    pub fn list_workspace_docs(&self, session_id: &str) -> Result<Vec<WorkspaceDocListing>, String> {
        let guard = self.read_session(session_id)?;
        let s = &*guard;
        Ok(s.workspace.list_all())
    }

    /// Read any document (text or binary) from the session's unified [`WorkspaceDocumentStore`].
    pub fn read_workspace_doc(
        &self,
        session_id: &str,
        path: &str,
    ) -> Result<Option<(DocRef, Vec<u8>)>, String> {
        let guard = self.read_session(session_id)?;
        let s = &*guard;
        let Some(doc_ref) = s.workspace.doc_ref(path).cloned() else {
            return Ok(None);
        };
        let Some(bytes) = s.workspace.read_bytes(path) else {
            return Ok(None);
        };
        Ok(Some((doc_ref, bytes.to_vec())))
    }

    /// Apply an atomic multi-file [`WorkspaceTransaction`] across ANY document types
    /// (`.pc`, JS/TS, WGSL shaders, custom engines, images/media), record ONE delta history
    /// step, run all interested [`WorkspaceReactor`]s, and broadcast their minimal patch events!
    pub fn apply_workspace_transaction(
        &self,
        session_id: &str,
        tx: WorkspaceTransaction,
    ) -> Result<(TransactionCommit, ReactorReport, Value), String> {
        let label = tx.label.clone();
        let author = tx.author.clone();
        let allowed_roots = self.allowed_roots();
        let (all_tx_paths, tx_pc_paths): (Vec<String>, Vec<String>) = {
            let mut all_set = std::collections::BTreeSet::new();
            let mut pc_set = std::collections::BTreeSet::new();
            for op in &tx.ops {
                match op {
                    DocOp::PutText { path, .. }
                    | DocOp::PutBlob { path, .. }
                    | DocOp::PatchText { path, .. }
                    | DocOp::Delete { path } => {
                        let norm = crate::workspace_store::normalize_doc_path(path)?;
                        if norm.starts_with("pc/") {
                            pc_set.insert(norm.clone());
                        }
                        all_set.insert(norm);
                    }
                    DocOp::Move { from, to } => {
                        let norm_from = crate::workspace_store::normalize_doc_path(from)?;
                        let norm_to = crate::workspace_store::normalize_doc_path(to)?;
                        if norm_from.starts_with("pc/") {
                            pc_set.insert(norm_from.clone());
                        }
                        if norm_to.starts_with("pc/") {
                            pc_set.insert(norm_to.clone());
                        }
                        all_set.insert(norm_from);
                        all_set.insert(norm_to);
                    }
                }
            }
            (all_set.into_iter().collect(), pc_set.into_iter().collect())
        };
        let (commit, report, snap) = {
            let mut guard = self.write_session(session_id)?;
            let s = &mut *guard;
            // Enforce the single `.pc` disk admission gate (`.pc` extension + configured
            // `paperclip.dirs` + `allowed_roots`) BEFORE committing any disk-backed workspace
            // transaction that touches `pc/*` (memory-only sessions allow companion sources).
            if !s.is_archive_session() && s.pc_disk_base_dir().is_some() {
                for pc_ws_path in &tx_pc_paths {
                    let rel = pc_ws_path.strip_prefix("pc/").unwrap_or(pc_ws_path.as_str());
                    s.validate_pc_disk_admission(rel, &allowed_roots)?;
                }
            }
            // M29 (`P1-06`): Enforce BOTH active reconciler FieldLock(s) AND hierarchical
            // FieldLease(s) BEFORE mutating history across document paths AND metadata field paths!
            let pre_meta = s.workspace.meta().clone();
            let mut lock_check_paths = all_tx_paths.clone();
            if let Some(ref next_meta) = tx.next_meta {
                lock_check_paths.extend(
                    crate::history_engine::compose::collect_meta_changed_field_paths(
                        &pre_meta, next_meta,
                    ),
                );
            }
            let lock_actor = tx.actor_id.as_deref().unwrap_or(tx.author.as_str());
            let parsed_paths: Vec<FieldPath> = lock_check_paths
                .iter()
                .map(|raw| {
                    if raw.contains(':') {
                        FieldPath::parse(raw)
                    } else {
                        FieldPath::from_workspace_path(raw)
                    }
                })
                .collect();
            s.reconciler
                .check_paths_authorized(lock_actor, None, &parsed_paths, now_epoch_ms())?;

            // Simulate sequential candidate document retention + UTF-8 validity across EVERY op
            // in `tx.ops` BEFORE `s.workspace.commit(tx)?`, so even a same-transaction
            // `PutBlob(assets/raw.bin)` -> `Move(assets/raw.bin -> pc/x.pc)` fails closed BEFORE
            // mutating history!
            {
                let mut sim_docs: BTreeMap<
                    String,
                    Option<(crate::workspace_store::RetentionPolicy, bool)>,
                > = BTreeMap::new();
                let lookup_sim = |p: &str,
                                  sim: &BTreeMap<
                    String,
                    Option<(crate::workspace_store::RetentionPolicy, bool)>,
                >|
                 -> Option<(crate::workspace_store::RetentionPolicy, bool)> {
                    if let Some(entry) = sim.get(p) {
                        return *entry;
                    }
                    let doc_ref = s.workspace.doc_ref(p)?;
                    let is_utf8 = s
                        .workspace
                        .read_bytes(p)
                        .map(|b| std::str::from_utf8(b.as_ref()).is_ok())
                        .unwrap_or(true);
                    Some((doc_ref.retention, is_utf8))
                };
                for op in &tx.ops {
                    match op {
                        DocOp::PutText {
                            path, retention, ..
                        } => {
                            let norm = crate::workspace_store::normalize_doc_path(path)?;
                            let ret = retention.unwrap_or_else(|| {
                                crate::workspace_store::default_retention_for_path(&norm)
                            });
                            if norm.starts_with("pc/")
                                && ret == crate::workspace_store::RetentionPolicy::ImmutableSource
                            {
                                return Err(format!(
                                    "ImmutableSource retention is not permitted under `pc/` (`{norm}`); store immutable sources under `sources/`."
                                ));
                            }
                            sim_docs.insert(norm, Some((ret, true)));
                        }
                        DocOp::PutBlob {
                            path,
                            bytes,
                            retention,
                            ..
                        } => {
                            let norm = crate::workspace_store::normalize_doc_path(path)?;
                            let ret = retention.unwrap_or_else(|| {
                                crate::workspace_store::default_retention_for_path(&norm)
                            });
                            let is_utf8 = std::str::from_utf8(bytes).is_ok();
                            if norm.starts_with("pc/") {
                                if ret == crate::workspace_store::RetentionPolicy::ImmutableSource {
                                    return Err(format!(
                                        "ImmutableSource retention is not permitted under `pc/` (`{norm}`); store immutable sources under `sources/`."
                                    ));
                                }
                                if !is_utf8 {
                                    return Err(format!(
                                        "Refusing non-UTF-8 Paperclip blob under `pc/` (`{norm}`)."
                                    ));
                                }
                            }
                            sim_docs.insert(norm, Some((ret, is_utf8)));
                        }
                        DocOp::PatchText { path, .. } => {
                            let norm = crate::workspace_store::normalize_doc_path(path)?;
                            if let Some((ret, _)) = lookup_sim(&norm, &sim_docs) {
                                sim_docs.insert(norm, Some((ret, true)));
                            }
                        }
                        DocOp::Delete { path } => {
                            let norm = crate::workspace_store::normalize_doc_path(path)?;
                            sim_docs.insert(norm, None);
                        }
                        DocOp::Move { from, to } => {
                            let norm_from = crate::workspace_store::normalize_doc_path(from)?;
                            let norm_to = crate::workspace_store::normalize_doc_path(to)?;
                            let moved = lookup_sim(&norm_from, &sim_docs);
                            if norm_to.starts_with("pc/") {
                                if let Some((ret, is_utf8)) = moved {
                                    if ret
                                        == crate::workspace_store::RetentionPolicy::ImmutableSource
                                    {
                                        return Err(format!(
                                            "ImmutableSource document `{norm_from}` cannot be moved under `pc/` (`{norm_to}`)."
                                        ));
                                    }
                                    if !is_utf8 {
                                        return Err(format!(
                                            "Refusing to move non-UTF-8 blob `{norm_from}` under `pc/` (`{norm_to}`)."
                                        ));
                                    }
                                }
                            }
                            sim_docs.insert(norm_from, None);
                            sim_docs.insert(norm_to, moved);
                        }
                    }
                }
            }
            // M27 (`P0-2`): Acquire the OS persist lock whenever THIS transaction will touch `.pc`
            // files OR author a metadata delta (`project.json`), so every journaled disk batch
            // holds its matching `PersistDirLock` at the type boundary!
            let has_meta_delta = tx.next_meta.as_ref().is_some_and(|m| m != &pre_meta);
            let held_persist_lock =
                if (!tx_pc_paths.is_empty() || has_meta_delta) && !s.is_archive_session() {
                    if let Some(root) = s.draft_persist_anchor().map(std::path::Path::to_path_buf) {
                        let dir = super::live_draft::live_draft_persist_dir(&root);
                        Some(crate::history_engine::persist::acquire_persist_lock(&dir)?)
                    } else {
                        None
                    }
                } else {
                    None
                };
            let verified_prior_fps = if !tx_pc_paths.is_empty() && !s.is_archive_session() {
                let pre_fps: BTreeMap<String, String> = tx_pc_paths
                    .iter()
                    .filter_map(|p| s.observed_pc_disk_fp(p).map(|fp| (p.clone(), fp)))
                    .collect();
                let fps =
                    super::live_draft::verify_disk_matches_snapshot_fps(s, &tx_pc_paths, &pre_fps)?;
                let _ = super::live_draft::prevalidate_main_disk_destinations(
                    s,
                    &tx_pc_paths,
                    &allowed_roots,
                    true,
                )?;
                Some(fps)
            } else {
                None
            };
            // C6 (`P1-03`): Record any `.pc` paths explicitly deleted or overwritten via `Move`
            // inside THIS transaction BEFORE committing so even a single-transaction
            // delete+recreate or move-over-existing allocates a fresh `IncarnationId`!
            let mut tx_pc_incarnation_breaks: std::collections::BTreeSet<String> =
                std::collections::BTreeSet::new();
            for op in &tx.ops {
                match op {
                    DocOp::Delete { path } => {
                        if let Ok(norm) = crate::workspace_store::normalize_doc_path(path) {
                            if let Some(clean) = norm.strip_prefix("pc/") {
                                tx_pc_incarnation_breaks.insert(clean.to_string());
                            }
                        }
                    }
                    DocOp::Move { from, to } => {
                        if let Ok(nf) = crate::workspace_store::normalize_doc_path(from) {
                            if let Some(clean) = nf.strip_prefix("pc/") {
                                tx_pc_incarnation_breaks.insert(clean.to_string());
                            }
                        }
                        if let Ok(nt) = crate::workspace_store::normalize_doc_path(to) {
                            if let Some(clean) = nt.strip_prefix("pc/") {
                                tx_pc_incarnation_breaks.insert(clean.to_string());
                            }
                        }
                    }
                    _ => {}
                }
            }
            let lock_actor_owned = tx
                .actor_id
                .as_deref()
                .unwrap_or(tx.author.as_str())
                .to_string();
            let rollback_snap = s.capture_rollback_snapshot();
            let pre_mutation_tree_sha = s.workspace.history().live_tree_sha256().to_string();
            s.workspace.history_mut().begin_deferred_compaction();
            let commit = match s.workspace.commit(tx) {
                Ok(c) => c,
                Err(err) => {
                    s.maybe_auto_compact_and_prune();
                    return Err(err);
                }
            };
            // C6 (`P1-03`): Sync committed metadata + run reactors + authorize ALL reactor-induced
            // metadata paths (`inferred_engine`, `skin_param_updates`, `pc_entries`) BEFORE ANY
            // host disk write so blocked mutations roll back cleanly with zero disk side effects!
            if commit.mutated {
                let committed_meta = s.workspace.meta().clone();
                s.apply_meta(&committed_meta);
                s.rev = s.workspace.rev();
            }
            let (mut report, derived_doc_paths) =
                match s.run_candidate_reactors_and_authorize_with_derived(
                    &self.reactors,
                    &commit.changed_paths,
                    WorkspaceChangeReason::Commit,
                    &pre_meta,
                    Some(&lock_actor_owned),
                    None,
                    commit.mutated,
                ) {
                    Ok(pair) => pair,
                    Err(err) => {
                        s.restore_rollback_snapshot(rollback_snap);
                        return Err(err);
                    }
                };
            // M27 (`P0-1`, `P0-2`, `P0-3`) + C6 (`P1-03`): Flush BOTH changed `.pc` files AND the
            // finalized post-reactor `project.json` metadata delta inside ONE SINGLE atomic,
            // lock-guarded disk batch (zero post-commit error-swallowing follow-up writes!).
            let mut durability_warning: Option<String> = None;
            let has_final_meta_delta = has_meta_delta || s.workspace.meta() != &pre_meta;
            if commit.mutated && !s.is_archive_session() {
                let pc_only_paths: Vec<String> = commit
                    .changed_paths
                    .iter()
                    .filter(|p| p.starts_with("pc/"))
                    .cloned()
                    .collect();
                if !pc_only_paths.is_empty() || has_final_meta_delta {
                    match s.persist_changed_workspace_pc_to_disk_checked(
                        &pc_only_paths,
                        &allowed_roots,
                        verified_prior_fps.as_ref(),
                        &pre_mutation_tree_sha,
                        Some(&pre_meta),
                        held_persist_lock.as_ref(),
                    ) {
                        Ok((_, warn)) => {
                            durability_warning = warn;
                        }
                        Err(err) => {
                            s.restore_rollback_snapshot(rollback_snap);
                            return Err(format!("Workspace transaction failed to persist to disk: {err}"));
                        }
                    }
                }
            }
            if commit.mutated {
                let final_meta = s.workspace.meta().clone();
                s.apply_meta(&final_meta);
            }
            s.maybe_auto_compact_and_prune();
            s.rev = s.workspace.rev();
            // M34/M35 (`P0-03`, `P1-05`) + C6 (`P1-03`): Ensure `.pc` rev history records
            // incarnation breaks for same-transaction delete+recreate / move-over-existing BEFORE
            // snapshotting the final post-commit content, AND record all touched workspace +
            // post-reactor metadata paths in `s.reconciler` concurrency history!
            if commit.mutated {
                for broken in &tx_pc_incarnation_breaks {
                    s.record_pc_rev_absence(broken, s.rev);
                }
                let pc_clean_paths: Vec<String> = commit
                    .changed_paths
                    .iter()
                    .filter_map(|p| p.strip_prefix("pc/").map(str::to_string))
                    .collect();
                if !pc_clean_paths.is_empty() {
                    s.snapshot_pc_files_at_current_rev(&pc_clean_paths);
                }
                let mut touched_fps: Vec<FieldPath> = commit
                    .changed_paths
                    .iter()
                    .map(|p| FieldPath::from_workspace_path(p))
                    .collect();
                for dp in &derived_doc_paths {
                    let fp = FieldPath::from_workspace_path(dp);
                    if !touched_fps.contains(&fp) {
                        touched_fps.push(fp);
                    }
                }
                for mp in crate::history_engine::compose::collect_meta_changed_field_paths(
                    &pre_meta,
                    s.workspace.meta(),
                ) {
                    let fp = FieldPath::parse(&mp);
                    if !touched_fps.contains(&fp) {
                        touched_fps.push(fp);
                    }
                }
                s.reconciler.record_concurrency_touch(
                    s.rev,
                    now_epoch_ms(),
                    Actor::from_origin(&author),
                    label.clone(),
                    touched_fps,
                );
            }
            if let Some(warn) = durability_warning {
                report.events.push(crate::workspace_reactors::ReactorEvent {
                    event_type: "durability_warning".to_string(),
                    payload: json!({ "warning": warn, "source": "workspace_tx" }),
                });
            }
            if commit.mutated && !commit.changed_paths.is_empty() {
                let pc_touched: Vec<String> = commit
                    .changed_paths
                    .iter()
                    .filter_map(|p| p.strip_prefix("pc/").map(str::to_string))
                    .collect();
                s.record_room_legacy_message(
                    MAIN_THREAD_ID,
                    ConversationMessage {
                        id: next_room_id("msg"),
                        at_ms: now_epoch_ms(),
                        role: "assistant".to_string(),
                        author,
                        text: format!(
                            "{} ({})",
                            label,
                            commit.changed_paths.join(", ")
                        ),
                        source_ids: Vec::new(),
                        pc_files_touched: pc_touched,
                        rev: Some(s.rev),
                        style_id: None,
                        quick_replies: Vec::new(),
                    },
                );
            }
            (commit, report, s.snapshot_json())
        };

        for ev in &report.events {
            self.emit(session_id, &ev.event_type, commit.rev, ev.payload.clone());
        }
        if commit.mutated {
            self.emit(
                session_id,
                "workspace_changed",
                commit.rev,
                json!({
                    "rev": commit.rev,
                    "checkpointId": commit.checkpoint_id,
                    "changedPaths": commit.changed_paths,
                    "reason": "commit",
                }),
            );
        }
        Ok((commit, report, snap))
    }

    /// Engine-agnostic async synthesis: dispatches to whichever registered [`EngineSynthesizer`]
    /// owns `style_id`, gives it a generic [`SynthesisHost`] (Vision, AI Vision JSON, and live
    /// `"synthesis_progress"` event broadcasting), persists any derived artifacts it produced,
    /// and applies its `.pc` / stage outputs cleanly onto the session.
    pub async fn synthesize_style_with_options(
        &self,
        session_id: &str,
        style_id: &str,
        author: &str,
        art_direction: Option<String>,
    ) -> Result<(SynthesizedOutput, Value), String> {
        let (synth, snap, _cp_id) = self
            .synthesize_style_with_options_and_label(
                session_id,
                style_id,
                author,
                art_direction,
                None,
            )
            .await?;
        Ok((synth, snap))
    }

    pub async fn synthesize_style_with_options_and_label(
        &self,
        session_id: &str,
        style_id: &str,
        author: &str,
        art_direction: Option<String>,
        checkpoint_label: Option<String>,
    ) -> Result<(SynthesizedOutput, Value, String), String> {
        let (title, sources, sources_files, rev_now, incarnation_now) = {
            let guard = self.read_session(session_id)?;
            let s = &*guard;
            (
                s.title.clone(),
                s.sources.clone(),
                s.workspace.bytes_map_under("sources/"),
                s.rev,
                s.incarnation,
            )
        };

        struct StoreSynthesisHost<'a> {
            store: &'a SessionStore,
            session_id: String,
            rev: u64,
        }

        impl crate::synthesis::SynthesisHost for StoreSynthesisHost<'_> {
            fn vision_capabilities(&self) -> crate::vision::VisionCapabilities {
                self.store.vision.capabilities()
            }

            fn ai_capabilities(&self) -> crate::designer::DesignerCapabilities {
                self.store.designer.capabilities()
            }

            fn vision<'a>(
                &'a self,
                op: VisionOp,
                image_bytes: &'a [u8],
            ) -> crate::synthesis::HostVisionFuture<'a> {
                self.store.vision.run(op, image_bytes)
            }

            fn ai_vision_json<'a>(
                &'a self,
                system_prompt: &'a str,
                user_prompt: &'a str,
                images: &'a [crate::designer::VisionImageInput],
            ) -> crate::synthesis::HostAiJsonFuture<'a> {
                self.store
                    .designer
                    .vision_json(system_prompt, user_prompt, images)
            }

            fn ai_generate_image<'a>(
                &'a self,
                prompt: &'a str,
                reference_images: &'a [crate::designer::VisionImageInput],
            ) -> crate::synthesis::HostAiImageFuture<'a> {
                self.store
                    .designer
                    .generate_image(prompt, reference_images)
            }

            fn report_progress(&self, progress: crate::synthesis::SynthesisProgress) {
                if let Ok(payload) = serde_json::to_value(&progress) {
                    self.store
                        .emit(&self.session_id, "synthesis_progress", self.rev, payload);
                }
            }
        }

        let req = crate::synthesis::SynthesisRequest {
            run_id: format!("synth-{}", now_epoch_ms()),
            style_id: style_id.to_string(),
            title,
            art_direction,
            sources,
            sources_files,
        };
        let host = StoreSynthesisHost {
            store: self,
            session_id: session_id.to_string(),
            rev: rev_now,
        };

        let result = self.synthesizers.synthesize(&req, &host).await?;
        self.apply_synthesized_output_with_label(
            session_id,
            result.output,
            result.derived_updates,
            author,
            checkpoint_label,
            Some(rev_now),
            Some(incarnation_now),
        )
    }

    /// Convenience async wrapper calling `synthesize_style_with_options(..., None)`.
    pub async fn synthesize_style_with_vision(
        &self,
        session_id: &str,
        style_id: &str,
        author: &str,
    ) -> Result<(SynthesizedOutput, Value), String> {
        self.synthesize_style_with_options(session_id, style_id, author, None)
            .await
    }

    fn apply_synthesized_output_with_label(
        &self,
        session_id: &str,
        synth: SynthesizedOutput,
        derived_updates: Vec<crate::synthesis::DerivedFileUpdate>,
        author: &str,
        checkpoint_label: Option<String>,
        expected_base_rev: Option<u64>,
        expected_incarnation: Option<u64>,
    ) -> Result<(SynthesizedOutput, Value, String), String> {
        let (rev, snap, checkpoint_id, reactor_events) = {
            // C9 (`P1-05`): Fence async synthesis against session close+reopen with the same ID!
            let mut guard = self.write_session_for_incarnation(session_id, expected_incarnation)?;
            let s = &mut *guard;

            // P0.8: Verify the workspace did NOT advance while asynchronous synthesis was running
            // so delayed synthesis can NEVER overwrite a newer cooperating edit!
            if let Some(base_rev) = expected_base_rev {
                if s.rev != base_rev {
                    return Err(format!(
                        "Revision conflict: workspace advanced from rev {base_rev} to {} while synthesis was running. Re-run synthesis against the latest workspace.",
                        s.rev
                    ));
                }
            }

            let held_persist_lock = if let Some(root) =
                s.draft_persist_anchor().map(std::path::Path::to_path_buf)
            {
                let dir = super::live_draft::live_draft_persist_dir(&root);
                Some(crate::history_engine::persist::acquire_persist_lock(&dir)?)
            } else {
                None
            };
            // C9 (`P1-06`, `P2-03`): Validate all synthesized staged variations (private ownership,
            // base_rev, and workspace path safety) UPFRONT before mutating any session or workspace state!
            let is_owner = collab_guard::is_local_owner_id(author)
                || author == "p:local-owner"
                || author == "human:designer";
            for v in &synth.staged_variations {
                if s.staging
                    .proposals
                    .iter()
                    .any(|existing| existing.id == v.id && existing.private && existing.origin != author)
                    && !is_owner
                {
                    return Err(format!(
                        "Permission denied: synthesized proposal \"{}\" collides with another participant's private draft.",
                        v.id
                    ));
                }
                if let Some(br) = v.base_rev {
                    dotwork_workspace_core::validate_base_rev(Some(br), s.rev)?;
                }
                for rel in v.code_writes.keys() {
                    let clean = super::channel_ops::sanitize_workspace_write_path(rel, true)?;
                    let ws = if clean.starts_with("code/") {
                        clean
                    } else {
                        format!("code/{clean}")
                    };
                    dotwork_workspace_core::WorkspacePath::parse(&ws)
                        .map_err(|e| format!("Invalid synthesized code path `{rel}`: {e}"))?;
                }
                for rel in v.asset_writes.keys() {
                    let clean = super::channel_ops::sanitize_workspace_write_path(rel, false)?;
                    dotwork_workspace_core::WorkspacePath::parse(&clean)
                        .map_err(|e| format!("Invalid synthesized asset path `{rel}`: {e}"))?;
                }
            }

            let prev_meta = s.workspace.meta().clone();
            // C9 (`P1-06`): Use the single shared `SessionRollbackSnapshot` (covering `designs`,
            // `removed_designs`, `pc_entries`, `html_cache`, `live_html_cache`, `mount_index`,
            // `pc_ast_cache`, `engine`, `rev`, and workspace history) + `prev_sources`!
            let rollback_snap = s.capture_rollback_snapshot();
            let prev_sources = s.sources.clone();

            let label = checkpoint_label.unwrap_or_else(|| friendly_style_label(&synth.style_id));
            let by = if author.eq_ignore_ascii_case("ai")
                || author.eq_ignore_ascii_case("assistant")
                || author.eq_ignore_ascii_case("mcp")
            {
                "ai"
            } else {
                "user"
            };
            let mut tx = WorkspaceTransaction::new(author, by, label);
            tx.style_id = Some(synth.style_id.clone());

            for upd in derived_updates {
                tx.ops.push(DocOp::PutBlob {
                    path: format!("sources/{}", upd.artifact.path),
                    bytes: upd.bytes,
                    media_type: Some(upd.artifact.media_type.clone()),
                    retention: Some(RetentionPolicy::ImmutableSource),
                });
                if let Some(src) = s.sources.iter_mut().find(|item| item.id == upd.source_id) {
                    if let Some(pal) = upd.refined_palette {
                        if !pal.is_empty() {
                            src.palette = pal;
                        }
                    }
                    src.derived.retain(|d| d.path != upd.artifact.path);
                    src.derived.push(upd.artifact);
                }
            }

            let palette = ingest::merged_project_palette(&s.sources);

            let mut touched = Vec::new();
            for (path, content) in &synth.pc_files {
                touched.push(path.clone());
                tx.ops.push(DocOp::PutText {
                    path: format!("pc/{path}"),
                    content: content.clone(),
                    media_type: None,
                    retention: Some(RetentionPolicy::Versioned),
                });
            }
            for entry in &mut s.pc_entries {
                entry.active = false;
            }
            for new_entry in &synth.pc_entries {
                if let Some(existing) = s.pc_entries.iter_mut().find(|e| e.path == new_entry.path) {
                    existing.target = new_entry.target.clone();
                    existing.label = new_entry.label.clone();
                    existing.active = new_entry.active;
                } else {
                    s.pc_entries.push(new_entry.clone());
                }
            }

            s.engine = Some(synth.engine.clone());
            s.render_module_id = synth.render_module_id.clone();
            s.last_style_id = Some(synth.style_id.clone());

            if let Some(ref book_bytes) = synth.book_json {
                tx.ops.push(DocOp::PutBlob {
                    path: "assets/book.json".to_string(),
                    bytes: book_bytes.clone(),
                    media_type: Some("application/json".to_string()),
                    retention: Some(RetentionPolicy::Versioned),
                });
            }
            if let Some(ref prev) = synth.preview_png {
                tx.ops.push(DocOp::PutBlob {
                    path: "preview.png".to_string(),
                    bytes: prev.clone(),
                    media_type: Some("image/png".to_string()),
                    retention: Some(RetentionPolicy::Versioned),
                });
            }

            // If targeting a render-module skin and a design is loaded, bind the extracted palette tokens.
            if synth.render_module_id.is_some() {
                if let Ok(d) = s.active_design_mut() {
                    let keys = ["gap", "deep", "far", "ink", "hot1", "hot2", "hot3"];
                    for (idx, k) in keys.iter().enumerate() {
                        if let Some(hex) = palette.get(idx) {
                            d.params.insert((*k).to_string(), Value::String(hex.clone()));
                        }
                    }
                }
            }

            let next_meta = s.capture_meta();
            // P1.6: Enforce active reconciler FieldLock(s) across touched docs AND design metadata
            // BEFORE mutating workspace or disk!
            {
                let mut lock_check_paths: Vec<String> = tx
                    .ops
                    .iter()
                    .flat_map(|op| match op {
                        DocOp::PutText { path, .. }
                        | DocOp::PutBlob { path, .. }
                        | DocOp::PatchText { path, .. }
                        | DocOp::Delete { path } => crate::workspace_store::normalize_doc_path(path)
                            .ok()
                            .into_iter()
                            .collect::<Vec<_>>(),
                        DocOp::Move { from, to } => crate::workspace_store::normalize_doc_path(from)
                            .ok()
                            .into_iter()
                            .chain(crate::workspace_store::normalize_doc_path(to).ok())
                            .collect::<Vec<_>>(),
                    })
                    .collect();
                lock_check_paths.extend(
                    crate::history_engine::compose::collect_meta_changed_field_paths(
                        s.workspace.meta(),
                        &next_meta,
                    ),
                );
                // C9 (`P1-05`): Enforce BOTH active `FieldLock`s AND active `FieldLease`s across
                // ALL original synthesis document writes AND metadata changes BEFORE commit!
                let auth_fps: Vec<FieldPath> = lock_check_paths
                    .iter()
                    .map(|p| {
                        if p.starts_with("design/") {
                            FieldPath::parse(p)
                        } else {
                            FieldPath::from_workspace_path(p)
                        }
                    })
                    .collect();
                if let Err(err) = s
                    .reconciler
                    .check_paths_authorized(author, None, &auth_fps, now_epoch_ms())
                {
                    s.sources = prev_sources;
                    s.restore_rollback_snapshot(rollback_snap);
                    return Err(format!("Synthesis blocked by active lock/lease: {err}"));
                }
            }
            tx.next_meta = Some(next_meta);
            // P0-4: Verify prior disk freshness of ALL `.pc` files targeted by synthesis under
            // `acquire_persist_lock` BEFORE mutating `s.workspace`!
            let pc_tx_paths: Vec<String> = synth
                .pc_files
                .iter()
                .map(|(p, _)| format!("pc/{p}"))
                .collect();
            let verified_prior_fps = if !s.is_archive_session() && !pc_tx_paths.is_empty() {
                let pre_fps: BTreeMap<String, String> = pc_tx_paths
                    .iter()
                    .filter_map(|p| s.observed_pc_disk_fp(p).map(|fp| (p.clone(), fp)))
                    .collect();
                match super::live_draft::verify_disk_matches_snapshot_fps(s, &pc_tx_paths, &pre_fps) {
                    Ok(fps) => Some(fps),
                    Err(err) => {
                        s.sources = prev_sources;
                        s.restore_rollback_snapshot(rollback_snap);
                        return Err(format!("Synthesis blocked by newer disk edits: {err}"));
                    }
                }
            } else {
                None
            };
            // C6 (`P1-03`): Record any `.pc` paths explicitly deleted or overwritten via `Move`
            // inside THIS transaction BEFORE committing so even a single-transaction
            // delete+recreate or move-over-existing allocates a fresh `IncarnationId`!
            let mut tx_pc_incarnation_breaks: std::collections::BTreeSet<String> =
                std::collections::BTreeSet::new();
            for op in &tx.ops {
                match op {
                    DocOp::Delete { path } => {
                        if let Ok(norm) = crate::workspace_store::normalize_doc_path(path) {
                            if let Some(clean) = norm.strip_prefix("pc/") {
                                tx_pc_incarnation_breaks.insert(clean.to_string());
                            }
                        }
                    }
                    DocOp::Move { from, to } => {
                        if let Ok(nf) = crate::workspace_store::normalize_doc_path(from) {
                            if let Some(clean) = nf.strip_prefix("pc/") {
                                tx_pc_incarnation_breaks.insert(clean.to_string());
                            }
                        }
                        if let Ok(nt) = crate::workspace_store::normalize_doc_path(to) {
                            if let Some(clean) = nt.strip_prefix("pc/") {
                                tx_pc_incarnation_breaks.insert(clean.to_string());
                            }
                        }
                    }
                    _ => {}
                }
            }
            let pre_mutation_tree_sha = s.workspace.history().live_tree_sha256().to_string();
            s.workspace.history_mut().begin_deferred_compaction();
            let commit = match s.workspace.commit(tx) {
                Ok(c) => c,
                Err(err) => {
                    s.sources = prev_sources;
                    s.restore_rollback_snapshot(rollback_snap);
                    return Err(err);
                }
            };
            s.rev = s.workspace.rev();
            let (mut report, synth_derived_docs) =
                match s.run_candidate_reactors_and_authorize_with_derived(
                    &self.reactors,
                    &commit.changed_paths,
                    WorkspaceChangeReason::Commit,
                    &prev_meta,
                    Some(author),
                    None,
                    true,
                ) {
                    Ok(pair) => pair,
                    Err(err) => {
                        s.sources = prev_sources;
                        s.restore_rollback_snapshot(rollback_snap);
                        return Err(err);
                    }
                };
            let durability_warning = match s.persist_changed_workspace_pc_to_disk_checked(
                &commit.changed_paths,
                &self.allowed_roots(),
                verified_prior_fps.as_ref(),
                &pre_mutation_tree_sha,
                Some(&prev_meta),
                held_persist_lock.as_ref(),
            ) {
                Ok((_, warn)) => warn,
                Err(err) => {
                    s.sources = prev_sources;
                    s.restore_rollback_snapshot(rollback_snap);
                    return Err(format!("Synthesis failed to persist `.pc` files: {err}"));
                }
            };
            let final_meta = s.workspace.meta().clone();
            s.apply_meta(&final_meta);
            s.maybe_auto_compact_and_prune();
            s.rev = s.workspace.rev();
            // C7 (`P1-06`): Record synthesis publication (docs + derived docs + metadata) in
            // reconciler concurrency history + `pc_incarnations`!
            if commit.mutated {
                let mut all_pub_paths = commit.changed_paths.clone();
                for dp in synth_derived_docs {
                    if !all_pub_paths.contains(&dp) {
                        all_pub_paths.push(dp);
                    }
                }
                let meta_paths = crate::history_engine::compose::collect_meta_changed_field_paths(
                    &prev_meta,
                    s.workspace.meta(),
                );
                s.record_workspace_publication(
                    s.rev,
                    author,
                    format!("Synthesized {}", synth.style_id),
                    &all_pub_paths,
                    &meta_paths,
                );
            }
            if let Some(warn) = durability_warning {
                report.events.push(crate::workspace_reactors::ReactorEvent {
                    event_type: "durability_warning".to_string(),
                    payload: json!({ "warning": warn, "source": "synthesize_from_sources" }),
                });
            }
            let cp_id = commit.checkpoint_id.unwrap_or_default();

            let source_ids: Vec<String> = s.sources.iter().map(|src| src.id.clone()).collect();
            let msg = ConversationMessage {
                id: format!("msg-{}", now_epoch_ms()),
                at_ms: now_epoch_ms(),
                role: "assistant".to_string(),
                author: author.to_string(),
                text: synth.summary.clone(),
                source_ids,
                pc_files_touched: touched,
                rev: Some(s.rev),
                style_id: Some(synth.style_id.clone()),
                quick_replies: synth.quick_replies.clone(),
            };
            s.record_room_legacy_message(MAIN_THREAD_ID, msg);

            // C7 (`P1-08`): Install synthesized variations through the canonical staging path
            // (preserving other collaborators' private drafts/seqs/receipts AND minting monotonic
            // `staged_seqs` + `attest` receipts for every newly installed proposal!).
            let prev_staging = s.staging.clone();
            s.staging
                .proposals
                .retain(|v| v.private && v.origin != author);
            let kept_ids: std::collections::BTreeSet<String> =
                s.staging.proposals.iter().map(|v| v.id.clone()).collect();
            s.staging.staged_seqs.retain(|k, _| kept_ids.contains(k));
            s.staging.staged_receipts.retain(|k, _| kept_ids.contains(k));
            s.staging.previewing_id = None;
            for v in &synth.staged_variations {
                let mut prop = v.clone();
                prop.origin = author.to_string();
                prop.status = "pending".to_string();
                if let Err(err) = super::channel_ops::staging::install_staged_proposal_into_session(
                    session_id, s, prop,
                ) {
                    s.staging = prev_staging;
                    return Err(err);
                }
            }

            (s.rev, s.snapshot_json(), cp_id, report.events)
        };

        for ev in reactor_events {
            self.emit(session_id, &ev.event_type, rev, ev.payload);
        }
        self.emit(
            session_id,
            "style_synthesized",
            rev,
            json!({
                "styleId": synth.style_id,
                "engine": synth.engine,
                "renderModuleId": synth.render_module_id,
                "summary": synth.summary,
                "quickReplies": synth.quick_replies,
                "stagedVariations": synth.staged_variations,
                "checkpointId": checkpoint_id,
                "rev": rev,
            }),
        );
        if !synth.staged_variations.is_empty() {
            self.emit(
                session_id,
                "command_applied",
                rev,
                json!({
                    "command": "variations.propose",
                    "origin": "ai",
                    "rev": rev,
                    "params": { "variations": synth.staged_variations },
                }),
            );
        }
        Ok((synth, snap, checkpoint_id))
    }

    /// Bridge `BlobStore` (`<dotproj>/blobs/<sha256>`) directly into the session's immutable
    /// `WorkspaceDocumentStore` (`sources/*`) so a Room attachment or committed canvas doodle
    /// feeds ANY engine's synthesis pipeline (built-in or custom) with zero duplicate uploads.
    pub fn promote_blob_to_source(
        &self,
        workspace_id: &str,
        sha256: &str,
        filename_override: Option<&str>,
        author: &str,
    ) -> Result<(Vec<ProjectSourceItem>, StyleSuggestionSet, Value), String> {
        let persist_dir = {
            self.try_read_session(workspace_id)
                .and_then(|s| s.source_path.clone())
        };
        let (mime, bytes) = self
            .blobs
            .get_with_dir(workspace_id, sha256, persist_dir.as_deref())
            .ok_or_else(|| format!("Blob \"{sha256}\" not found in workspace \"{workspace_id}\"."))?;
        let ext = match mime.as_str() {
            "image/png" => "png",
            "image/jpeg" => "jpg",
            "image/webp" => "webp",
            "image/gif" => "gif",
            "image/svg+xml" => "svg",
            "application/pdf" => "pdf",
            "application/json" => "json",
            "audio/mpeg" => "mp3",
            "audio/wav" => "wav",
            "video/mp4" => "mp4",
            _ => "bin",
        };
        let filename = filename_override
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| format!("blob-{}.{ext}", &sha256[..sha256.len().min(12)]));
        self.ingest_attachments(
            workspace_id,
            vec![AttachmentInput {
                filename,
                bytes: Some(bytes),
                disk_path: None,
                media_type: Some(mime),
                role: None,
                note: None,
            }],
            author,
        )
    }

    /// Return the unified list of rendering engine pipelines for this workspace:
    /// - All compiled built-in `EngineSynthesizer` pipelines (Brushwork, Skin, HTML)
    /// - ALL custom engines discovered dynamically under `engines/*/schema.json` (reading optional
    ///   `"pipeline"` config or synthesizing a default custom-engine pipeline automatically so
    ///   completely custom engines follow their own pipeline with zero Rust/Studio edits).
    pub fn describe_session_pipelines(&self, workspace_id: &str) -> Result<Value, String> {
        let (active_target, sources, engine_files, doodle_count) = {
            let guard = self.read_session(workspace_id)?;
            let s = &*guard;
            let active_target = s
                .pc_entries
                .iter()
                .find(|e| e.active)
                .map(|e| e.target.clone())
                .or_else(|| s.engine.clone())
                .unwrap_or_else(|| "html".to_string());
            (
                active_target,
                s.sources.clone(),
                s.workspace.text_map_under("engines/"),
                s.doodle.len(),
            )
        };

        let mut pipelines = self.synthesizers.describe_pipelines(&sources);
        let mut seen_targets: std::collections::HashSet<String> =
            pipelines.iter().map(|p| p.target_id.clone()).collect();

        for (rel, content) in &engine_files {
            if !rel.ends_with("schema.json") {
                continue;
            }
            if let Some(custom_spec) = crate::synthesis::parse_custom_engine_pipeline(content) {
                if seen_targets.insert(custom_spec.target_id.clone()) {
                    pipelines.push(custom_spec);
                }
            }
        }

        let vision_caps = self.vision.capabilities();
        let ai_caps = self.designer.capabilities();
        Ok(json!({
            "workspaceId": workspace_id,
            "activeTarget": active_target,
            "doodleStrokeCount": doodle_count,
            "pipelines": pipelines,
            "hostCapabilities": {
                "vision": vision_caps,
                "ai": ai_caps,
                "draftStaging": true,
                "blobStore": true,
                "doodleBoard": true,
            }
        }))
    }

    /// Broadcast a live `synthesis_progress` event from any authorized channel participant
    /// (allowing external agents driving a completely custom engine's pipeline to stream native
    /// stage progress directly into Studio UI).
    pub fn report_channel_pipeline_progress(
        &self,
        workspace_id: &str,
        session_id: &str,
        mut progress: crate::synthesis::SynthesisProgress,
    ) -> Result<crate::synthesis::SynthesisProgress, String> {
        let now_ms = now_epoch_ms();
        let (principal_id, rev) = {
            let guard = self.read_session(workspace_id)?;
            let s = &*guard;
            let sess = s
                .roster_session(session_id)
                .ok_or_else(|| format!("Unknown channel session \"{session_id}\"."))?;
            crate::channel::authorize_command(
                sess.principal.policy,
                crate::channel::WorkspaceCommandKind::ThreadPostMessageOrStep,
            )?;
            (sess.principal.id.clone(), s.rev)
        };
        self.rate_limiter
            .lock()
            .check_and_record(&principal_id, crate::channel::RateBucketKind::ThreadPost, now_ms)?;
        progress.fraction = progress.fraction.clamp(0.0, 1.0);
        if progress.total_steps == 0 && !progress.steps.is_empty() {
            progress.total_steps = progress.steps.len();
        }
        let payload = serde_json::to_value(&progress).unwrap_or_else(|_| json!({}));
        self.emit(workspace_id, "synthesis_progress", rev, payload);
        Ok(progress)
    }

    /// Engine-agnostic Vision ML primitive (CoreML / Qwen cutout or layer decomposition) operating
    /// purely on workspace-scoped `BlobStore` references and storing derived PNG layer(s) back into
    /// `BlobStore` — usable identically by Brushwork AND any custom engine pipeline!
    pub async fn run_channel_media_vision(
        &self,
        workspace_id: &str,
        session_id: &str,
        op: VisionOp,
        blob_sha256: &str,
    ) -> Result<Value, String> {
        let now_ms = now_epoch_ms();
        let (principal_id, persist_dir) = {
            let guard = self.read_session(workspace_id)?;
            let s = &*guard;
            let sess = s
                .roster_session(session_id)
                .ok_or_else(|| format!("Unknown channel session \"{session_id}\"."))?;
            crate::channel::authorize_command(
                sess.principal.policy,
                crate::channel::WorkspaceCommandKind::DocMutate,
            )?;
            (sess.principal.id.clone(), s.source_path.clone())
        };
        self.rate_limiter
            .lock()
            .check_and_record(&principal_id, crate::channel::RateBucketKind::DocMutate, now_ms)?;
        let (_mime, input_bytes) = self
            .blobs
            .get_with_dir(workspace_id, blob_sha256, persist_dir.as_deref())
            .ok_or_else(|| format!("Blob \"{blob_sha256}\" not found in workspace."))?;

        let result = self.vision.run(op, &input_bytes).await?;
        let cutout_blob = if let Some(ref bytes) = result.cutout_png {
            Some(self.blobs.put_in_dir(
                workspace_id,
                bytes,
                "vision-cutout.png",
                Some("image/png"),
                persist_dir.as_deref(),
            )?)
        } else {
            None
        };
        let mask_blob = if let Some(ref bytes) = result.mask_png {
            Some(self.blobs.put_in_dir(
                workspace_id,
                bytes,
                "vision-mask.png",
                Some("image/png"),
                persist_dir.as_deref(),
            )?)
        } else {
            None
        };
        let mut layers_json = Vec::with_capacity(result.layers.len());
        for layer in &result.layers {
            let blob = self.blobs.put_in_dir(
                workspace_id,
                &layer.bytes,
                &format!("layer-{}.png", layer.id),
                Some(&layer.mime_type),
                persist_dir.as_deref(),
            )?;
            layers_json.push(json!({
                "id": layer.id,
                "label": layer.label,
                "blob": blob,
            }));
        }
        Ok(json!({
            "ok": true,
            "provider": result.provider,
            "op": op,
            "cutoutBlob": cutout_blob,
            "maskBlob": mask_blob,
            "layers": layers_json,
        }))
    }

    /// Engine-agnostic raster image generation primitive conditioned on optional workspace `BlobRef`s,
    /// storing the generated PNG directly into workspace-scoped `BlobStore` and returning its `BlobRef`.
    pub async fn run_channel_media_generate(
        &self,
        workspace_id: &str,
        session_id: &str,
        prompt: &str,
        reference_blob_shas: &[String],
        name: Option<&str>,
    ) -> Result<Value, String> {
        let now_ms = now_epoch_ms();
        let (principal_id, persist_dir) = {
            let guard = self.read_session(workspace_id)?;
            let s = &*guard;
            let sess = s
                .roster_session(session_id)
                .ok_or_else(|| format!("Unknown channel session \"{session_id}\"."))?;
            crate::channel::authorize_command(
                sess.principal.policy,
                crate::channel::WorkspaceCommandKind::DocMutate,
            )?;
            (sess.principal.id.clone(), s.source_path.clone())
        };
        self.rate_limiter
            .lock()
            .check_and_record(&principal_id, crate::channel::RateBucketKind::DocMutate, now_ms)?;
        let mut refs = Vec::new();
        for sha in reference_blob_shas {
            if sha.trim().is_empty() {
                continue;
            }
            let (mime, bytes) = self
                .blobs
                .get_with_dir(workspace_id, sha, persist_dir.as_deref())
                .ok_or_else(|| format!("Reference blob \"{sha}\" not found in workspace."))?;
            refs.push(crate::designer::VisionImageInput {
                mime_type: mime,
                data_base64: B64.encode(&bytes),
            });
        }
        let png_bytes = self.designer.generate_image(prompt, &refs).await?;
        let fname = name
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("generated.png");
        let blob = self.blobs.put_in_dir(
            workspace_id,
            &png_bytes,
            fname,
            Some("image/png"),
            persist_dir.as_deref(),
        )?;
        Ok(json!({ "ok": true, "blob": blob }))
    }

    /// Engine-agnostic pipeline runner for `/channel` & MCP:
    /// - Promotes any referenced `blob_shas` into `sources/*` first.
    /// - If a built-in `EngineSynthesizer` owns `style_id`, executes it directly.
    /// - Otherwise (e.g. a completely custom engine under `engines/<name>/schema.json`), returns a
    ///   structured `"agent_driven"` handoff carrying the engine's `EnginePipelineSpec`, promoted
    ///   sources, live doodle strokes, and host capabilities so any agent can run that custom
    ///   engine's pipeline using `pipeline.progress`, `vision`, `blobs`, and private draft staging.
    #[allow(clippy::too_many_arguments)]
    pub async fn run_channel_pipeline(
        &self,
        workspace_id: &str,
        session_id: Option<&str>,
        style_id: Option<&str>,
        target_id: Option<&str>,
        art_direction: Option<&str>,
        blob_shas: &[String],
        author: &str,
    ) -> Result<Value, String> {
        if let Some(sid) = session_id {
            let guard = self.read_session(workspace_id)?;
            let s = &*guard;
            let sess = s
                .roster_session(sid)
                .ok_or_else(|| format!("Unknown channel session \"{sid}\"."))?;
            crate::channel::authorize_command(
                sess.principal.policy,
                crate::channel::WorkspaceCommandKind::DocMutate,
            )?;
        }

        let mut promoted = Vec::new();
        for sha in blob_shas {
            if sha.trim().is_empty() {
                continue;
            }
            let (items, _, _) = self.promote_blob_to_source(workspace_id, sha, None, author)?;
            promoted.extend(items);
        }

        if let Some(sid) = style_id.map(str::trim).filter(|s| !s.is_empty()) {
            if self.synthesizers.owns_style(sid) {
                let (synth, _snap) = self
                    .synthesize_style_with_options(
                        workspace_id,
                        sid,
                        author,
                        art_direction.map(str::to_string),
                    )
                    .await?;
                return Ok(json!({
                    "mode": "builtin",
                    "styleId": synth.style_id,
                    "engine": synth.engine,
                    "summary": synth.summary,
                    "promotedSources": promoted,
                    "stagedVariations": synth.staged_variations,
                }));
            }
        }

        let described = self.describe_session_pipelines(workspace_id)?;
        let requested_target = target_id
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .or_else(|| {
                described
                    .get("activeTarget")
                    .and_then(Value::as_str)
                    .map(str::to_string)
            });
        let matched_pipeline = described
            .get("pipelines")
            .and_then(Value::as_array)
            .and_then(|arr| {
                arr.iter().find(|p| {
                    let target_match = requested_target.as_deref().is_some_and(|t| {
                        p.get("targetId").and_then(Value::as_str) == Some(t)
                    });
                    let style_match = style_id.is_some_and(|sid| {
                        p.get("styles")
                            .and_then(Value::as_array)
                            .is_some_and(|styles| {
                                styles
                                    .iter()
                                    .any(|st| st.get("id").and_then(Value::as_str) == Some(sid))
                            })
                    });
                    target_match || style_match
                })
            })
            .cloned();
        let doodle_strokes = self.list_channel_doodle_strokes(workspace_id, None)?;
        Ok(json!({
            "mode": "agent_driven",
            "targetId": requested_target,
            "styleId": style_id,
            "artDirection": art_direction,
            "pipeline": matched_pipeline,
            "promotedSources": promoted,
            "doodleStrokes": doodle_strokes,
            "hostCapabilities": described.get("hostCapabilities").cloned().unwrap_or_else(|| json!({})),
        }))
    }
}
