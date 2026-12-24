//! Live-draft CAS persistence, startup classification, and Phase 0.5 sibling hydration
//! extracted from `sessions/live_draft.rs`.

use super::*;

impl SessionStore {
    /// Read a `.pc` file from an active Take ref if present, falling back to canonical `main`.
    pub fn read_pc_file_on_ref(
        &self,
        session_id: &str,
        ref_name: Option<&str>,
        rel_path: &str,
    ) -> Result<Option<String>, String> {
        let guard = self.read_session(session_id)?;
        let rel = guard.normalize_pc_rel(rel_path);
        let ws_path = format!("pc/{rel}");
        if let Some(ref_key) = ref_name.map(str::trim).filter(|s| !s.is_empty()) {
            let needs_hydrate = !guard.persisted_drafts_hydrated;
            drop(guard);
            if needs_hydrate {
                let mut wguard = self.write_session(session_id)?;
                self.hydrate_persisted_live_draft_if_present(&mut wguard, ref_key)?;
            }
            let rguard = self.read_session(session_id)?;
            if let Some(view) = rguard.workspace.history().project_ref(ref_key) {
                if let Some(text) = view.read_text(&ws_path) {
                    return Ok(Some(text));
                }
            }
        } else {
            drop(guard);
        }
        self.read_pc_file(session_id, &rel)
    }

    /// Resolve a ref name (such as `"main"` or `"take/..."`) to its current beat ID, hydrating
    /// persisted Takes first so MCP `dotwork_take create --fromRef main` works cleanly.
    pub fn resolve_ref_to_beat(
        &self,
        session_id: &str,
        ref_name: &str,
    ) -> Result<Option<String>, String> {
        let needs_hydrate = {
            let guard = self.read_session(session_id)?;
            !guard.persisted_drafts_hydrated
        };
        if needs_hydrate {
            let mut guard = self.write_session(session_id)?;
            self.hydrate_persisted_live_draft_if_present(&mut guard, ref_name)?;
        }
        let guard = self.read_session(session_id)?;
        Ok(guard
            .workspace
            .history()
            .resolve_ref(ref_name)
            .map(str::to_string))
    }

    /// Snapshot the current disk fingerprint for a `.pc` path (for MCP slice callers that want
    /// atomic disk-freshness verification alongside Take base-hash checking).
    pub fn read_pc_disk_fingerprint(
        &self,
        session_id: &str,
        rel_path: &str,
    ) -> Result<Option<String>, String> {
        let guard = self.read_session(session_id)?;
        let rel = guard.normalize_pc_rel(rel_path);
        let ws_path = format!("pc/{rel}");
        let Some(dst) = resolve_ws_path_on_disk(&guard, &ws_path) else {
            return Ok(None);
        };
        Ok(Some(disk_baseline_fingerprint(&dst)?))
    }

    pub(crate) fn verify_persisted_generation_for_write(
        &self,
        s: &crate::sessions::Session,
        dir: &Path,
    ) -> Result<(), String> {
        match crate::history_engine::persist::read_head_generation_strict(dir)? {
            Some(disk_gen) => {
                if !s.persisted_draft_head_exists {
                    return Err(format!(
                        "Persisted draft store was created by another session (disk generation {disk_gen}). Reload before persisting."
                    ));
                }
                if disk_gen != s.persisted_draft_generation {
                    return Err(format!(
                        "Persisted draft store was updated by another session (disk generation {disk_gen} != session generation {}). Reload before persisting.",
                        s.persisted_draft_generation
                    ));
                }
            }
            None => {
                if s.persisted_draft_head_exists {
                    return Err(format!(
                        "Persisted draft head.json disappeared since hydration (expected generation {}). Refusing to overwrite.",
                        s.persisted_draft_generation
                    ));
                }
            }
        }
        Ok(())
    }

    fn build_persisted_draft_meta(
        s: &crate::sessions::Session,
    ) -> crate::history_engine::persist::PersistedDraftMeta {
        let non_empty_baselines = s
            .draft_disk_baselines
            .iter()
            .filter(|(_, m)| !m.is_empty())
            .map(|(k, m)| (k.clone(), m.clone()))
            .collect();
        let non_empty_beat_baselines = s
            .beat_disk_baselines
            .iter()
            .filter(|(_, m)| !m.is_empty())
            .map(|(k, m)| (k.clone(), m.clone()))
            .collect();
        let non_empty_pending_deletes = s
            .draft_pending_deletes
            .iter()
            .filter(|(_, set)| !set.is_empty())
            .map(|(k, set)| (k.clone(), set.clone()))
            .collect();
        let non_empty_hydrated_meta_conflicts = s
            .draft_hydrated_meta_conflicts
            .iter()
            .filter(|(_, list)| !list.is_empty())
            .map(|(k, list)| (k.clone(), list.clone()))
            .collect();
        let non_empty_host_disk_images: BTreeMap<
            String,
            BTreeMap<String, crate::history_engine::persist::PersistedHostDiskProvenance>,
        > = s
            .beat_host_disk_images
            .iter()
            .filter(|(_, m)| !m.is_empty())
            .map(|(bid, m)| {
                let encoded = m
                    .iter()
                    .map(|(ws_path, prov)| {
                        let p = match prov {
                            crate::sessions::HostDiskProvenance::Published { dst, bytes } => {
                                crate::history_engine::persist::PersistedHostDiskProvenance::Published {
                                    dst: dst.to_string_lossy().to_string(),
                                    bytes_b64: base64::Engine::encode(
                                        &base64::engine::general_purpose::STANDARD,
                                        bytes.as_ref(),
                                    ),
                                }
                            }
                            crate::sessions::HostDiskProvenance::PublishedDeleted { dst } => {
                                crate::history_engine::persist::PersistedHostDiskProvenance::PublishedDeleted {
                                    dst: dst.to_string_lossy().to_string(),
                                }
                            }
                            crate::sessions::HostDiskProvenance::MemoryOnly => {
                                crate::history_engine::persist::PersistedHostDiskProvenance::MemoryOnly
                            }
                        };
                        (ws_path.clone(), p)
                    })
                    .collect();
                (bid.clone(), encoded)
            })
            .collect();
        crate::history_engine::persist::PersistedDraftMeta {
            disk_baselines: non_empty_baselines,
            beat_disk_baselines: non_empty_beat_baselines,
            pending_deletes: non_empty_pending_deletes,
            requested_scopes: s.draft_requested_scopes.clone(),
            hydrated_meta_conflicts: non_empty_hydrated_meta_conflicts,
            beat_hydrated_meta_conflicts: s.beat_hydrated_meta_conflicts.clone(),
            beat_host_disk_images: non_empty_host_disk_images,
            last_disk_flushed_non_pc: s.last_disk_flushed_non_pc.clone(),
            companion_states: BTreeMap::new(),
        }
    }

    pub(crate) fn persist_live_draft_store_if_disk_backed(
        &self,
        s: &mut crate::sessions::Session,
    ) -> Result<Option<String>, String> {
        let Some(root) = s.draft_persist_anchor().map(Path::to_path_buf) else {
            return Ok(None);
        };
        let dir = live_draft_persist_dir(&root);
        let lock = crate::history_engine::persist::acquire_persist_lock(&dir)?;
        self.verify_persisted_generation_for_write(s, &dir)?;
        let draft_meta = Self::build_persisted_draft_meta(s);
        let (new_gen, head_sync_warn) = if s.persisted_draft_needs_full_rewrite {
            let res = s
                .workspace
                .history()
                .save_to_dir_with_meta_and_tx_locked(&dir, &lock, Some(&draft_meta), None)?;
            s.persisted_draft_needs_full_rewrite = false;
            res
        } else {
            s.workspace
                .history()
                .append_latest_beat_to_dir_with_meta_locked(&dir, &lock, Some(&draft_meta))?
        };
        s.persisted_draft_generation = new_gen;
        s.persisted_draft_head_exists = true;
        s.persisted_drafts_hydrated = true;
        Ok(head_sync_warn)
    }

    pub(crate) fn persist_live_draft_store_full_with_held_lock(
        &self,
        s: &mut crate::sessions::Session,
        dir: &Path,
        lock: &crate::history_engine::persist::PersistDirLock,
    ) -> Result<Option<String>, String> {
        self.persist_live_draft_store_full_with_held_lock_and_tx(s, dir, lock, None)
    }

    pub(crate) fn persist_live_draft_store_full_with_held_lock_and_tx(
        &self,
        s: &mut crate::sessions::Session,
        dir: &Path,
        lock: &crate::history_engine::persist::PersistDirLock,
        committed_tx_id: Option<&str>,
    ) -> Result<Option<String>, String> {
        self.verify_persisted_generation_for_write(s, dir)?;
        let draft_meta = Self::build_persisted_draft_meta(s);
        let (new_gen, head_sync_warn) = s
            .workspace
            .history()
            .save_to_dir_with_meta_and_tx_locked(dir, lock, Some(&draft_meta), committed_tx_id)?;
        s.persisted_draft_needs_full_rewrite = false;
        s.persisted_draft_generation = new_gen;
        s.persisted_draft_head_exists = true;
        s.persisted_drafts_hydrated = true;
        Ok(head_sync_warn)
    }

    pub(crate) fn persist_live_draft_store_full(
        &self,
        s: &mut crate::sessions::Session,
    ) -> Result<Option<String>, String> {
        let Some(root) = s.draft_persist_anchor().map(Path::to_path_buf) else {
            return Ok(None);
        };
        let dir = live_draft_persist_dir(&root);
        let lock = crate::history_engine::persist::acquire_persist_lock(&dir)?;
        self.persist_live_draft_store_full_with_held_lock(s, &dir, &lock)
    }

    pub(crate) fn persist_annotation_mutation_if_disk_backed(
        &self,
        s: &mut crate::sessions::Session,
        beat_id: &str,
    ) -> Result<Option<String>, String> {
        let Some(root) = s.draft_persist_anchor().map(Path::to_path_buf) else {
            return Ok(None);
        };
        let dir = live_draft_persist_dir(&root);
        let lock = crate::history_engine::persist::acquire_persist_lock(&dir)?;
        self.verify_persisted_generation_for_write(s, &dir)?;
        let draft_meta = Self::build_persisted_draft_meta(s);
        let (new_gen, head_sync_warn) = if s.persisted_draft_needs_full_rewrite {
            let res = s.workspace.history().save_to_dir_with_meta_and_tx_locked(
                &dir,
                &lock,
                Some(&draft_meta),
                None,
            )?;
            s.persisted_draft_needs_full_rewrite = false;
            res
        } else {
            s.workspace.history().append_annotation_mutation_locked(
                &dir,
                &lock,
                beat_id,
                Some(&draft_meta),
            )?
        };
        s.persisted_draft_generation = new_gen;
        s.persisted_draft_head_exists = true;
        s.persisted_drafts_hydrated = true;
        Ok(head_sync_warn)
    }

    /// Field-by-field semantic tree equivalence for **`open_session`-ONLY startup classification**
    /// (Contract 3.2): compares host-backed documents (`pc/*`, `code/*`, `assets/*`, `shaders/*`,
    /// `brushwork/*`, `dotwork.toml`, authored `preview.png`) and host-observable `project.json`
    /// metadata while ignoring immutable `sources/*`, `derived/*`, absent ephemeral `preview.png`,
    /// and `DesignMembership::LegacyUnspecified` vs `Explicit` wrappers.
    ///
    /// NEVER called during Phase 0.5 live-session hydration (which compares exact `compute_hash()`
    /// strictly against in-memory `main`).
    pub(crate) fn trees_semantically_equivalent_for_startup(
        persisted: &crate::history_engine::TreeSnapshot,
        disk_fresh: &crate::history_engine::TreeSnapshot,
    ) -> bool {
        fn is_host_backed_startup_doc(path: &str) -> bool {
            path.starts_with("pc/")
                || path.starts_with("code/")
                || path.starts_with("assets/")
                || path.starts_with("shaders/")
                || path.starts_with("brushwork/")
                || path == "dotwork.toml"
                || path == "preview.png"
        }
        fn collect_host_docs<'a>(
            snap: &'a crate::history_engine::TreeSnapshot,
        ) -> Vec<(&'a str, &'a str, crate::workspace_store::DocKind)> {
            snap.docs
                .iter()
                .filter(|(k, _)| is_host_backed_startup_doc(k))
                .map(|(k, v)| (k.as_str(), v.sha256.as_str(), v.kind))
                .collect()
        }
        let mut p_docs = collect_host_docs(persisted);
        let d_docs = collect_host_docs(disk_fresh);
        // Ignore retired ephemeral `preview.png` noise if persisted has it but disk does not.
        if !disk_fresh.docs.contains_key("preview.png") {
            p_docs.retain(|(k, _, _)| *k != "preview.png");
        }
        if p_docs != d_docs {
            return false;
        }
        // Compare host-observable `project.json` metadata fields (ignoring `last_style_id` and
        // `design_membership` wrapper differences on v1 trees).
        persisted.meta.engine == disk_fresh.meta.engine
            && persisted.meta.render_module_id == disk_fresh.meta.render_module_id
            && persisted.meta.active_design_id == disk_fresh.meta.active_design_id
            && persisted.meta.pc_entries == disk_fresh.meta.pc_entries
            && persisted.meta.design_states == disk_fresh.meta.design_states
    }

    /// **`open_session`-ONLY** startup classifier (Contract 3.2): called while holding the startup
    /// `PersistDirLock` continuously from crash recovery through initial disk load so no concurrent
    /// publisher can race startup.
    ///
    /// Classifies persisted CAS state into one of the four explicit [`StartupDisposition`] states:
    /// - `FreshNoHead`: no `head.json` on disk (`persisted_drafts_hydrated` stays `false` for Phase 0.5).
    /// - `CorruptStore`: `head.json` or reachable CAS blobs/trees corrupt/missing (`open_session`
    ///   succeeds `Ok`, while `persisted_drafts_hydrated` stays `false` so writes & non-`main` reads
    ///   fail closed).
    /// - `ResumedExact`: valid `head.json` semantically equivalent to fresh disk for ANY
    ///   `undo_stack.len() >= 1` (including stage-only Take workspaces! Gate A1).
    /// - `ReconstructedOfflineDisk`: valid `head.json` diverged from offline disk -> grafts
    ///   surviving Takes preserving visibility/author/label/notes (Gate F1b), bumps `rev` past
    ///   `persisted.rev`, and marks `persisted_draft_needs_full_rewrite = true`.
    pub(crate) fn classify_and_hydrate_startup_locked(
        &self,
        s: &mut crate::sessions::Session,
        dir: &Path,
        lock: &crate::history_engine::persist::PersistDirLock,
    ) -> dotwork_workspace_store::StartupDisposition {
        if let Err(err) = lock.assert_matches(dir) {
            return dotwork_workspace_store::StartupDisposition::CorruptStore { error: err };
        }
        if !dir.join("head.json").is_file() {
            s.persisted_drafts_hydrated = false;
            s.persisted_draft_head_exists = false;
            return dotwork_workspace_store::StartupDisposition::FreshNoHead;
        }
        match self.hydrate_persisted_live_draft_inner(s, dir, Some(lock), true) {
            Ok(disp) => disp,
            Err(err) => {
                s.persisted_drafts_hydrated = false;
                dotwork_workspace_store::StartupDisposition::CorruptStore { error: err }
            }
        }
    }

    /// Phase 5 (`session.refresh_from_cas`): reload locked `head.json` under an already-held
    /// `PersistDirLock` without clobbering unsaved host files.
    pub(crate) fn run_phase05_refresh_locked(
        &self,
        s: &mut crate::sessions::Session,
        dir: &Path,
        lock: &crate::history_engine::persist::PersistDirLock,
    ) -> Result<dotwork_workspace_store::StartupDisposition, String> {
        self.hydrate_persisted_live_draft_inner(s, dir, Some(lock), false)
    }

    /// Phase 0.5 coordinator entry hook: runs in-memory exact-hash sibling hydration under an
    /// already-held `SessionWriteGuard` and returns the explicit [`StartupDisposition`] so the
    /// coordinator can enqueue `Invalidation::RefChanged` and wake `OutboxDispatcher` post-lock.
    pub(crate) fn run_phase05_sibling_hydration(
        &self,
        s: &mut crate::sessions::Session,
        _target_ref: &str,
    ) -> Result<dotwork_workspace_store::StartupDisposition, String> {
        if s.persisted_drafts_hydrated || s.persisted_draft_head_exists {
            return Ok(dotwork_workspace_store::StartupDisposition::FreshNoHead);
        }
        let Some(root) = s.draft_persist_anchor().map(Path::to_path_buf) else {
            s.persisted_drafts_hydrated = true;
            return Ok(dotwork_workspace_store::StartupDisposition::FreshNoHead);
        };
        let dir = live_draft_persist_dir(&root);
        if !dir.is_dir() {
            return Ok(dotwork_workspace_store::StartupDisposition::FreshNoHead);
        }
        self.hydrate_persisted_live_draft_inner(s, &dir, None, false)
    }

    /// Rehydrate ALL previously persisted unsaved Takes from `~/.dotwork/history/<project_hash>/live-draft/`
    /// once per session so touching one Take after a restart never erases sibling Takes in `head.json`.
    /// Fails closed on corrupt/unreadable stores or dangling refs without marking hydration complete,
    /// preventing any subsequent stage/discard from overwriting unreadable persisted drafts!
    pub(crate) fn hydrate_persisted_live_draft_if_present(
        &self,
        s: &mut crate::sessions::Session,
        _ref_name: &str,
    ) -> Result<(), String> {
        if let dotwork_workspace_store::StartupDisposition::CorruptStore { ref error } =
            s.startup_disposition
        {
            return Err(error.clone());
        }
        if s.persisted_drafts_hydrated || s.persisted_draft_head_exists {
            return Ok(());
        }
        let Some(root) = s.draft_persist_anchor().map(Path::to_path_buf) else {
            s.persisted_drafts_hydrated = true;
            return Ok(());
        };
        let dir = live_draft_persist_dir(&root);
        if !dir.is_dir() || !dir.join("head.json").is_file() {
            // Keep `persisted_drafts_hydrated = false` while no `head.json` exists yet so a
            // sibling session writing gen 1 is picked up cleanly by Phase 0.5!
            s.persisted_draft_head_exists = false;
            return Ok(());
        }
        let _ = self.hydrate_persisted_live_draft_inner(s, &dir, None, false)?;
        Ok(())
    }

    fn hydrate_persisted_live_draft_inner(
        &self,
        s: &mut crate::sessions::Session,
        dir: &Path,
        held_lock: Option<&crate::history_engine::persist::PersistDirLock>,
        is_startup_classifier: bool,
    ) -> Result<dotwork_workspace_store::StartupDisposition, String> {
        // Hold the OS directory lock across `head.json` + journal selection/loading so a
        // concurrent writer publishing a new generation and pruning older journals cannot race
        // this reader!
        let _owned_lock = match held_lock {
            Some(lock) => {
                lock.assert_matches(dir)?;
                None
            }
            None => Some(crate::history_engine::persist::acquire_persist_lock(dir)?),
        };
        if !dir.join("head.json").is_file() {
            // Leave `persisted_drafts_hydrated = false` until a `head.json` actually exists or
            // is written by this session so peer sessions creating gen 1 are always discovered!
            s.persisted_draft_head_exists = false;
            return Ok(dotwork_workspace_store::StartupDisposition::FreshNoHead);
        }
        let loaded = GraphHistoryStore::load_from_dir_with_meta(&dir).map_err(|err| {
            format!(
                "Failed to reload persisted live draft from {}: {err}. Refusing to overwrite existing draft store.",
                dir.display()
            )
        })?;
        let persisted = loaded.store;
        let loaded_gen = loaded.generation;
        let (
            loaded_baselines,
            loaded_pending_deletes,
            loaded_scopes,
            loaded_hydrated_conflicts,
            loaded_beat_hydrated_conflicts,
        ) = if loaded.had_embedded_meta {
            (
                loaded.draft_meta.disk_baselines,
                loaded.draft_meta.pending_deletes,
                loaded.draft_meta.requested_scopes,
                loaded.draft_meta.hydrated_meta_conflicts,
                loaded.draft_meta.beat_hydrated_meta_conflicts,
            )
        } else {
            let legacy_scopes = load_legacy_draft_scopes_strict(&dir).map_err(|err| {
                format!(
                    "Failed to reload persisted draft scopes from {}: {err}. Refusing to overwrite existing draft store.",
                    dir.display()
                )
            })?;
            (
                load_draft_baselines(&dir),
                BTreeMap::new(),
                legacy_scopes,
                BTreeMap::new(),
                BTreeMap::new(),
            )
        };
        // P1-4: Reconstruct ALL persisted Takes into cloned temporary state FIRST and commit into
        // `s` ONLY AFTER every Take succeeds, so a corrupt or failing Nth Take NEVER leaves half-
        // hydrated Takes or baselines in the live session!
        let mut tmp_baselines = s.draft_disk_baselines.clone();
        let mut tmp_beat_baselines = s.beat_disk_baselines.clone();
        let mut tmp_pending_deletes = s.draft_pending_deletes.clone();
        let mut tmp_scopes = s.draft_requested_scopes.clone();
        let mut tmp_hydrated_meta_conflicts = s.draft_hydrated_meta_conflicts.clone();
        let mut tmp_beat_hydrated_meta_conflicts = s.beat_hydrated_meta_conflicts.clone();
        let mut tmp_beat_host_disk_images = s.beat_host_disk_images.clone();
        let mut tmp_last_disk_flushed_non_pc = s.last_disk_flushed_non_pc.clone();

        // Contract 3.2 vs Phase 0.5:
        // - During `open_session` startup (`is_startup_classifier == true`), resume wholesale for
        //   ANY `undo_stack.len() >= 1` (including stage-only Take workspaces! Gate A1) whenever
        //   `trees_semantically_equivalent_for_startup` holds!
        // - During Phase 0.5 live-session hydration (`is_startup_classifier == false`), resume
        //   wholesale ONLY when `beats().len() == 1`, `undo_stack().len() > 1`, AND exact
        //   `compute_hash()` matches in-memory `main` (preserving in-place attachments & leases!).
        let persisted_rev = persisted.rev();
        let can_resume_persisted_graph = if is_startup_classifier {
            s.workspace.history().beats().len() == 1
                && !persisted.undo_stack().is_empty()
                && Self::trees_semantically_equivalent_for_startup(
                    persisted.live_view().tree_snapshot(),
                    s.workspace.history().live_view().tree_snapshot(),
                )
        } else {
            s.workspace.history().beats().len() == 1
                && persisted.undo_stack().len() > 1
                && persisted.live_view().tree_snapshot().compute_hash()
                    == s.workspace.history().live_view().tree_snapshot().compute_hash()
        };

        let mut tmp_history = if can_resume_persisted_graph {
            for (bid, map) in loaded.draft_meta.beat_disk_baselines {
                let dst = tmp_beat_baselines.entry(bid).or_default();
                for (k, v) in map {
                    dst.entry(k).or_insert(v);
                }
            }
            for (bid, conflicts) in &loaded_beat_hydrated_conflicts {
                tmp_beat_hydrated_meta_conflicts
                    .entry(bid.clone())
                    .or_insert_with(|| conflicts.clone());
            }
            for (bid, prov_map) in loaded.draft_meta.beat_host_disk_images {
                let dst_map = tmp_beat_host_disk_images.entry(bid).or_default();
                for (ws_path, p) in prov_map {
                    let decoded = match p {
                        crate::history_engine::persist::PersistedHostDiskProvenance::Published {
                            dst,
                            bytes_b64,
                        } => {
                            let bytes = base64::Engine::decode(
                                &base64::engine::general_purpose::STANDARD,
                                &bytes_b64,
                            )
                            .map_err(|e| {
                                format!(
                                    "Corrupt persisted host-disk provenance for `{ws_path}`: {e}"
                                )
                            })?;
                            crate::sessions::HostDiskProvenance::Published {
                                dst: PathBuf::from(dst),
                                bytes: std::sync::Arc::from(bytes.into_boxed_slice()),
                            }
                        }
                        crate::history_engine::persist::PersistedHostDiskProvenance::PublishedBlob {
                            dst,
                            sha256,
                        } => {
                            let bytes = persisted
                                .blob_store()
                                .get(&sha256)
                                .ok_or_else(|| {
                                    format!(
                                        "Missing CAS blob `{sha256}` for persisted host-disk provenance `{ws_path}`"
                                    )
                                })?;
                            crate::sessions::HostDiskProvenance::Published {
                                dst: PathBuf::from(dst),
                                bytes,
                            }
                        }
                        crate::history_engine::persist::PersistedHostDiskProvenance::PublishedDeleted {
                            dst,
                        } => crate::sessions::HostDiskProvenance::PublishedDeleted {
                            dst: PathBuf::from(dst),
                        },
                        crate::history_engine::persist::PersistedHostDiskProvenance::MemoryOnly => {
                            crate::sessions::HostDiskProvenance::MemoryOnly
                        }
                    };
                    dst_map.entry(ws_path).or_insert(decoded);
                }
            }
            for (ws_path, fp) in loaded.draft_meta.last_disk_flushed_non_pc {
                tmp_last_disk_flushed_non_pc.entry(ws_path).or_insert(fp);
            }
            persisted.clone()
        } else {
            s.workspace.history().clone()
        };

        for (ref_k, map) in loaded_baselines {
            let dst = tmp_baselines.entry(ref_k).or_default();
            for (k, v) in map {
                dst.entry(k).or_insert(v);
            }
        }
        for (ref_k, set) in loaded_pending_deletes {
            tmp_pending_deletes.entry(ref_k).or_default().extend(set);
        }
        for (ref_k, scope) in loaded_scopes {
            tmp_scopes.entry(ref_k).or_insert(scope);
        }
        // M32 (`P0-03`): NEVER import raw persisted `b-N` keys from `loaded_beat_hydrated_conflicts`
        // directly into `tmp_beat_hydrated_meta_conflicts` (reconstructed Takes allocate fresh
        // sequential beat IDs in `tmp_history`!). Instead, resolve each persisted Take's own
        // authoritative conflict snapshot by walking `persisted`'s DAG and bind it ONLY to the
        // newly minted beat ID created in `tmp_history`!
        let resolve_persisted_beat_conflicts =
            |start_bid: &str| -> Option<Vec<crate::history_engine::CompositionConflict>> {
                let mut seen = std::collections::BTreeSet::new();
                let mut cur = Some(start_bid.to_string());
                let p_main = persisted.live_beat_id();
                while let Some(bid) = cur {
                    if bid == p_main || !seen.insert(bid.clone()) {
                        break;
                    }
                    if let Some(snap) = loaded_beat_hydrated_conflicts.get(&bid) {
                        return Some(snap.clone());
                    }
                    cur = persisted.get_beat(&bid).and_then(|b| b.parent_id.clone());
                }
                None
            };
        for (ref_k, conflicts) in loaded_hydrated_conflicts {
            if !conflicts.is_empty() {
                let dst = tmp_hydrated_meta_conflicts.entry(ref_k).or_default();
                for c in conflicts {
                    if !dst.iter().any(|e| e.path == c.path && e.reason == c.reason) {
                        dst.push(c);
                    }
                }
            }
        }

        let persisted_take_refs: Vec<(String, String)> = persisted
            .refs()
            .iter()
            .filter(|(name, _)| name.as_str() != MAIN_REF && !name.starts_with("git/"))
            .map(|(name, beat)| (name.clone(), beat.clone()))
            .collect();

        let current_main_meta = s.workspace.meta().clone();
        let mut reconstructed_any = false;
        let persisted_take_refs = if can_resume_persisted_graph {
            Vec::new()
        } else {
            persisted_take_refs
        };
        for (take_ref, persisted_draft_beat) in persisted_take_refs {
            if tmp_history.resolve_ref(&take_ref).is_some() {
                continue;
            }
            let persisted_draft_view = persisted.project_ref(&take_ref).ok_or_else(|| {
                format!(
                    "Failed to project persisted take `{take_ref}` at beat `{persisted_draft_beat}`. Refusing to overwrite existing draft store."
                )
            })?;
            // Diff against the TRUE fork ancestor (LCA of persisted `main` and the draft Take) so
            // unrelated collaborator edits on `main` are NEVER misclassified as draft changes!
            let persisted_base_view = persisted
                .lca_beat(persisted.live_beat_id(), &persisted_draft_beat)
                .and_then(|lca| persisted.project_beat(&lca))
                .unwrap_or_else(|| persisted.live_view());
            let persisted_diff = diff_tree_paths(&persisted_base_view, &persisted_draft_view);
            let persisted_base_meta = &persisted_base_view.tree_snapshot().meta;
            let persisted_draft_meta = &persisted_draft_view.tree_snapshot().meta;
            let meta_changed = persisted_base_meta != persisted_draft_meta;
            if persisted_diff.is_empty() && !meta_changed {
                // Preserve empty named Takes across restarts too (e.g. created via `dotwork_take create`).
                tmp_history
                    .create_take(&take_ref, None)
                    .map_err(|e| format!("Failed to restore empty take `{take_ref}`: {e}"))?;
                reconstructed_any = true;
                continue;
            }

            let ref_baselines = tmp_baselines.entry(take_ref.clone()).or_default();
            let mut ops: Vec<DocOp> = Vec::new();
            for item in &persisted_diff {
                let Some(path) = item.get("path").and_then(Value::as_str) else {
                    continue;
                };
                if !ref_baselines.contains_key(path) {
                    let fp = match persisted_base_view.read_bytes_strict(path)? {
                        Some(base_bytes) => crate::sessions::sha256_hex(base_bytes.as_ref()),
                        None => MISSING_BASELINE_SENTINEL.to_string(),
                    };
                    ref_baselines.insert(path.to_string(), fp);
                }
                let kind = item
                    .get("changeKind")
                    .and_then(Value::as_str)
                    .unwrap_or("modified");
                if kind == "removed" {
                    // If the freshly opened workspace omits this host file (e.g. plain Vite folder
                    // restart after staging deletion of a previously published file), preserve the
                    // deletion intent in `draft_pending_deletes` so Keep still deletes it instead
                    // of collapsing into an empty ancestor no-op!
                    if tmp_history.live_view().effective_doc_ref(path).is_none() {
                        tmp_pending_deletes
                            .entry(take_ref.clone())
                            .or_default()
                            .insert(path.to_string());
                    } else {
                        ops.push(DocOp::Delete {
                            path: path.to_string(),
                        });
                    }
                } else if let Some(doc_ref) = persisted_draft_view.effective_doc_ref(path) {
                    let media = Some(doc_ref.media_type.clone());
                    let retention = Some(doc_ref.retention);
                    if doc_ref.kind == crate::workspace_store::DocKind::Text {
                        let text = persisted_draft_view
                            .read_text_strict(path)?
                            .ok_or_else(|| {
                                format!("Hydration integrity error: missing text doc `{path}`.")
                            })?;
                        ops.push(DocOp::PutText {
                            path: path.to_string(),
                            content: text,
                            media_type: media,
                            retention,
                        });
                    } else {
                        let bytes = persisted_draft_view
                            .read_bytes_strict(path)?
                            .ok_or_else(|| {
                                format!("Hydration integrity error: missing blob doc `{path}`.")
                            })?;
                        ops.push(DocOp::PutBlob {
                            path: path.to_string(),
                            media_type: media,
                            bytes: bytes.to_vec(),
                            retention,
                        });
                    }
                }
            }
            let source_ref_vis = persisted.ref_visibility(&take_ref);
            let source_beat_meta = persisted.get_beat(&persisted_draft_beat);
            let graft_author = source_beat_meta
                .map(|b| b.author.as_str())
                .unwrap_or("live-bar");
            let graft_by = source_beat_meta
                .map(|b| b.by.as_str())
                .unwrap_or("user");
            let graft_label = source_beat_meta
                .map(|b| b.label.as_str())
                .filter(|s| !s.is_empty())
                .unwrap_or("Restored unsaved draft");
            if ops.is_empty() && !meta_changed {
                tmp_history
                    .create_take(&take_ref, None)
                    .map_err(|e| format!("Failed to restore take `{take_ref}`: {e}"))?;
                tmp_history.set_ref_visibility(&take_ref, source_ref_vis);
                reconstructed_any = true;
                continue;
            }
            tmp_history
                .create_take(&take_ref, None)
                .map_err(|e| format!("Failed to restore take `{take_ref}`: {e}"))?;
            tmp_history.set_ref_visibility(&take_ref, source_ref_vis.clone());
            let mut tx = WorkspaceTransaction::new(graft_author, graft_by, graft_label);
            tx.ops = ops;
            // M32 (`P0-03`): Reconcile this Take's persisted per-beat conflict snapshot (including
            // explicit `Some(vec![])` resolution tombstones!) from `persisted`'s own beat namespace
            // before re-evaluating against `current_main_meta`!
            let persisted_beat_snap = resolve_persisted_beat_conflicts(&persisted_draft_beat);
            match &persisted_beat_snap {
                Some(snap) if snap.is_empty() => {
                    tmp_hydrated_meta_conflicts.remove(&take_ref);
                }
                Some(snap) => {
                    let dst = tmp_hydrated_meta_conflicts
                        .entry(take_ref.clone())
                        .or_default();
                    for c in snap {
                        if !dst.iter().any(|e| e.path == c.path && e.reason == c.reason) {
                            dst.push(c.clone());
                        }
                    }
                }
                None => {}
            }
            if meta_changed {
                // M26/M28 (`P0-6`, `P0-10`): Per-key conflict-preserving 3-way metadata merge keeps
                // ALL unrelated `main` edits alongside non-conflicting Take edits AND records any
                // unresolved metadata conflicts explicitly on the session so Prepare/Keep MUST
                // surface `HasConflicts` instead of silently overwriting `main`!
                let (merged_meta, meta_conflicts) =
                    crate::history_engine::compose::three_way_merge_project_meta_preserving_take_conflicts_with_report(
                        persisted_base_meta,
                        &current_main_meta,
                        persisted_draft_meta,
                        &persisted_draft_beat,
                        persisted.live_beat_id(),
                    );
                if !meta_conflicts.is_empty() {
                    // M29 (`P0-05`): Merge newly detected restart conflicts with any previously
                    // persisted unresolved conflicts — never wipe persisted conflicts on a second
                    // restart after an unrelated document save rewrites the Take onto the new main!
                    let dst = tmp_hydrated_meta_conflicts
                        .entry(take_ref.clone())
                        .or_default();
                    for c in meta_conflicts {
                        if !dst.iter().any(|e| e.path == c.path && e.reason == c.reason) {
                            dst.push(c);
                        }
                    }
                }
                tx.next_meta = Some(merged_meta);
            }
            tmp_history.begin_deferred_compaction();
            let commit_out = tmp_history
                .commit_tx_on(
                    &take_ref,
                    tx,
                    crate::history_engine::BeatKind::Edit,
                    true,
                    None,
                    Vec::new(),
                    None,
                )
                .map_err(|e| format!("Failed to commit restored take `{take_ref}`: {e}"))?;
            let mut committed_bid = commit_out.beat_id;
            // M33 (`P1-04`): If a Take with unresolved hydrated metadata conflicts converged to be
            // byte-and-metadata identical to current `main` (`committed_bid == None`), NEVER attach
            // its Take-specific conflicts to the shared `main` beat! Mint a dedicated Take-only
            // provenance beat so historical `main` forks are never polluted.
            if committed_bid.is_none()
                && tmp_hydrated_meta_conflicts
                    .get(&take_ref)
                    .is_some_and(|c| !c.is_empty())
            {
                let prov = tmp_history
                    .record_metadata_resolution_beat_on(
                        &take_ref,
                        "dotwork",
                        "Preserve hydrated Take conflict provenance",
                    )
                    .map_err(|e| {
                        format!("Failed to preserve conflict provenance for `{take_ref}`: {e}")
                    })?;
                committed_bid = prov.beat_id;
            }
            if let Some(ref bid) = committed_bid {
                if let Some(src_beat) = source_beat_meta {
                    tmp_history.copy_beat_provenance_from(bid, src_beat);
                }
                if let Some(map) = tmp_baselines.get(&take_ref).cloned() {
                    tmp_beat_baselines.insert(bid.clone(), map);
                }
                if let Some(conflicts) = tmp_hydrated_meta_conflicts.get(&take_ref).cloned() {
                    if !conflicts.is_empty() {
                        tmp_beat_hydrated_meta_conflicts.insert(bid.clone(), conflicts);
                    }
                } else if matches!(persisted_beat_snap.as_ref(), Some(snap) if snap.is_empty()) {
                    tmp_beat_hydrated_meta_conflicts.insert(bid.clone(), Vec::new());
                }
            }
            reconstructed_any = true;
        }
        // Also bind any hydrated conflicts on directly restored (non-reconstructed) Take tips
        // to their beat IDs so branching from a raw historical beat ID preserves provenance (`P0-01`),
        // NEVER attaching Take-specific conflicts to `main`'s shared live beat (`P1-04`)!
        let ref_conflict_pairs: Vec<(String, Vec<crate::history_engine::CompositionConflict>)> =
            tmp_hydrated_meta_conflicts
                .iter()
                .filter(|(rk, c)| rk.as_str() != MAIN_REF && !c.is_empty())
                .map(|(rk, c)| (rk.clone(), c.clone()))
                .collect();
        for (ref_k, conflicts) in ref_conflict_pairs {
            if let Some(bid) = tmp_history.resolve_ref(&ref_k).map(str::to_string) {
                let target_bid = if bid == tmp_history.live_beat_id() {
                    tmp_history
                        .record_metadata_resolution_beat_on(
                            &ref_k,
                            "dotwork",
                            "Preserve hydrated Take conflict provenance",
                        )
                        .ok()
                        .and_then(|o| o.beat_id)
                        .unwrap_or(bid)
                } else {
                    bid
                };
                if target_bid != tmp_history.live_beat_id() {
                    tmp_beat_hydrated_meta_conflicts
                        .entry(target_bid)
                        .or_insert(conflicts);
                }
            }
        }
        let grafted_take_refs: Vec<String> = tmp_history
            .refs()
            .keys()
            .filter(|k| k.as_str() != MAIN_REF)
            .cloned()
            .collect();
        *s.workspace.history_mut() = tmp_history;
        let disposition = if can_resume_persisted_graph {
            if is_startup_classifier {
                s.rev = s.rev.max(s.workspace.rev());
            } else {
                // Gate E5b: Phase 0.5 wholesale resume NEVER regresses `main_rev` (e.g. after
                // `title.set` / `driver.set`) and guarantees a strictly monotonic jump past both!
                let next_rev = s.rev.max(s.workspace.rev()).saturating_add(1);
                s.workspace.history_mut().raise_rev_floor(next_rev);
                s.rev = s.workspace.rev();
            }
            let resumed_meta = s.workspace.meta().clone();
            s.apply_meta(&resumed_meta);
            s.beat_host_disk_images = tmp_beat_host_disk_images;
            s.last_disk_flushed_non_pc = tmp_last_disk_flushed_non_pc;
            // C7 (`P1-03`): Set conservative reconciler retained floor to `s.rev` AND snapshot
            // current `.pc` files at `s.rev` so pre-restart stale `baseRev < s.rev` operations
            // never bypass concurrency reconciliation against missing pre-restart entries!
            s.reconciler.invalidate_undo_entries_after_global_restore(s.rev);
            let live_pc_rels: Vec<String> = s
                .workspace
                .text_map_under("pc/")
                .into_keys()
                .collect();
            s.snapshot_pc_files_at_current_rev(&live_pc_rels);
            dotwork_workspace_store::StartupDisposition::ResumedExact {
                generation: loaded_gen,
            }
        } else {
            if is_startup_classifier {
                // Contract 3.2: ReconstructedOfflineDisk advances `main_rev = persisted.rev + 1`
                // on BOTH `s.rev` and `s.workspace.history()` (one single authoritative `main_rev`!)
                // and raises `retained_rev_floor` so stale pre-restart `baseRev` never bypasses
                // reconciliation against the diverged offline disk!
                let target_rev = s.rev.max(persisted_rev.saturating_add(1));
                s.workspace.history_mut().raise_rev_floor(target_rev);
                s.rev = s.workspace.rev();
                s.reconciler.invalidate_undo_entries_after_global_restore(s.rev);
                let live_pc_rels: Vec<String> = s
                    .workspace
                    .text_map_under("pc/")
                    .into_keys()
                    .collect();
                s.snapshot_pc_files_at_current_rev(&live_pc_rels);
            }
            dotwork_workspace_store::StartupDisposition::ReconstructedOfflineDisk {
                persisted_generation: loaded_gen,
                grafted_take_refs,
            }
        };
        s.draft_disk_baselines = tmp_baselines;
        s.beat_disk_baselines = tmp_beat_baselines;
        s.draft_pending_deletes = tmp_pending_deletes;
        s.draft_requested_scopes = tmp_scopes;
        s.draft_hydrated_meta_conflicts = tmp_hydrated_meta_conflicts;
        s.beat_hydrated_meta_conflicts = tmp_beat_hydrated_meta_conflicts;
        // M35 (`P1-02`): Run session-aware compaction ONLY AFTER all reconstructed side maps are
        // installed onto `s`, so threshold auto-compaction preserves beat-keyed conflict provenance!
        s.maybe_auto_compact_and_prune();
        s.persisted_drafts_hydrated = true;
        s.persisted_draft_generation = loaded_gen;
        s.persisted_draft_head_exists = true;
        if reconstructed_any || (is_startup_classifier && !can_resume_persisted_graph) {
            // Reconstructed Take beats carry fresh sequential IDs in this process, so force a
            // clean full-generation journal publication on the next persist before allowing
            // incremental appends!
            s.persisted_draft_needs_full_rewrite = true;
        }
        Ok(disposition)
    }

    // (`live_draft_manifest*`, `live_draft_source_map`, `live_draft_compile_pc*`,
    // `live_draft_read_file*`, and `ensure_persisted_drafts_hydrated_for_ref` moved to
    // `sessions/live_draft_read.rs`.)

}
