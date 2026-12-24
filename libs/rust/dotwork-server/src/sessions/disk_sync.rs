//! Session host disk sync, companion tracking, manifest meta sync, and compaction provenance
//! extracted from `sessions/mod.rs`.

use super::*;

impl Session {
    /// Record a legacy-shaped system/assistant message into the unified Room state (generating a
    /// non-colliding monotonic ID if empty) and mirror it for backward-compatible archive exports.
    pub(crate) fn record_room_legacy_message(&mut self, thread: &str, mut msg: ConversationMessage) {
        let now = now_epoch_ms();
        if msg.id.trim().is_empty() {
            msg.id = next_room_id("msg");
        }
        if msg.at_ms == 0 {
            msg.at_ms = now;
        }
        let room_msg = RoomMessage::from_legacy(thread, &msg);
        let (_stored, inserted) = self.room.append_message(room_msg, now);
        if inserted {
            if let Some(ref sp) = self.source_path {
                let _ = self.room.persist_to_dotproj_dir(sp);
            }
        }
    }

    /// Flush committed `.pc` text writes and deletions back to disk when this session is backed
    /// by an exploded `.dotproj/` directory, a `.pc` folder, or a single `.pc` file.
    /// Call ONLY after `workspace.commit` + `recent_studio_pc_hashes` update, and NEVER for
    /// `tool:fs-watch` / `p:filesystem` disk-originated edits.
    ///
    /// Returns the clean relative `.pc` paths actually persisted to disk, or an explicit error
    /// if any filesystem write/rename/delete fails. `last_flushed_disk_pc` is updated ONLY after
    /// the corresponding disk write succeeds.
    /// Persist `.pc` writes/removals (plus any paired `.pc.tsx`/`.pc.css` companions) through
    /// ONE journaled, fingerprint-checked `apply_disk_batch_atomic_with_journal_checked` batch.
    /// P1.8: Return the true last-observed or last-flushed on-disk SHA-256 for a `pc/*` path
    /// (preferring `last_flushed_disk_pc` so unpublished S1 duplicate-ID normalization in memory
    /// never causes a false freshness mismatch against actual disk bytes), falling back to the
    /// live workspace snapshot for paths not yet observed on disk.
    pub(crate) fn observed_pc_disk_fp(&self, ws_path: &str) -> Option<String> {
        if let Some(clean) = ws_path.strip_prefix("pc/") {
            if let Some(snap) = self.last_flushed_disk_pc.get(clean) {
                return Some(snap.sha256.clone());
            }
        }
        self.workspace
            .history()
            .live_view()
            .read_bytes(ws_path)
            .map(|b| sha256_hex(b.as_ref()))
    }

    pub(crate) fn persist_pc_changes_to_disk_checked(
        &mut self,
        written: &[(String, String)],
        removed: &[String],
        allowed_roots: &[PathBuf],
        expected_prior_fps: Option<&BTreeMap<PathBuf, String>>,
        pre_mutation_tree_sha: &str,
        held_persist_lock: Option<&crate::history_engine::persist::PersistDirLock>,
    ) -> Result<(Vec<String>, Option<String>), String> {
        if written.is_empty() && removed.is_empty() {
            return Ok((Vec::new(), None));
        }
        let Some(sp) = self.source_path.clone() else {
            return Ok((Vec::new(), None));
        };
        let path_allowed = |p: &Path| {
            if allowed_roots.is_empty() {
                return true;
            }
            let resolved = SessionStore::canonical_or_absolute(p);
            allowed_roots
                .iter()
                .any(|root| resolved.starts_with(&SessionStore::canonical_or_absolute(root)))
        };
        if !path_allowed(&sp) {
            return Err(format!(
                "Refusing to persist .pc changes outside allowed workspace roots: {}",
                sp.display()
            ));
        }
        let (mut ops, persisted_written, persisted_removed, persisted_paths) =
            self.prepare_pc_disk_ops(written, removed, allowed_roots)?;
        let (companion_ops, removed_companions, restored_companions, companion_expected_fps) =
            live_draft::prepare_companion_disk_ops(
                self,
                written,
                removed,
                None,
                allowed_roots,
                pre_mutation_tree_sha,
            )?;
        ops.extend(companion_ops);
        let merged_expected_fps = expected_prior_fps.map(|base| {
            let mut m = base.clone();
            for (k, v) in &companion_expected_fps {
                m.entry(k.clone()).or_insert_with(|| v.clone());
            }
            m
        });
        let tx_dir = self
            .draft_persist_anchor()
            .map(|root| live_draft::live_draft_persist_dir(root).join("disk-tx"));
        let tx_journal = match (tx_dir.as_deref(), held_persist_lock) {
            (Some(dir), Some(lock)) => Some((dir, lock)),
            (Some(_), None) if !ops.is_empty() => {
                return Err(
                    "Internal error: journaled .pc persistence requires a held PersistDirLock."
                        .to_string(),
                );
            }
            _ => None,
        };
        let durability_warning = apply_disk_batch_atomic_with_journal_checked(
            &ops,
            tx_journal,
            merged_expected_fps.as_ref(),
        )?;
        self.record_persisted_companion_fps(&ops);
        for (rel, ext) in removed_companions {
            self.removed_pc_companions
                .entry(rel)
                .or_default()
                .insert(ext);
        }
        for (rel, ext) in restored_companions {
            if let Some(set) = self.removed_pc_companions.get_mut(&rel) {
                set.remove(&ext);
                if set.is_empty() {
                    self.removed_pc_companions.remove(&rel);
                }
            }
        }
        self.record_persisted_pc_flush(&persisted_written, &persisted_removed);
        Ok((persisted_paths, durability_warning))
    }

    /// True when this session is backed by a packed archive (path-backed `.dotproj`/`.dotwork` or
    /// inline `dotprojBase64`/`dotworkBase64` payload) rather than loose files on disk.
    pub(crate) fn is_archive_session(&self) -> bool {
        self.is_inline_archive
            || (self.pc_root_dir.is_none()
                && self
                    .source_path
                    .as_ref()
                    .is_some_and(|p| !p.is_dir()))
    }

    /// M30 (`P0-01`, `P2-01`): Atomic snapshot of ALL Take side-state maps so create, fork,
    /// retire, discard, and persistence-error rollback NEVER diverge on a single map.
    pub(crate) fn snapshot_take_side_state(&self) -> TakeSideStateSnapshot {
        TakeSideStateSnapshot {
            draft_disk_baselines: self.draft_disk_baselines.clone(),
            beat_disk_baselines: self.beat_disk_baselines.clone(),
            draft_pending_deletes: self.draft_pending_deletes.clone(),
            draft_requested_scopes: self.draft_requested_scopes.clone(),
            draft_hydrated_meta_conflicts: self.draft_hydrated_meta_conflicts.clone(),
            beat_hydrated_meta_conflicts: self.beat_hydrated_meta_conflicts.clone(),
            beat_host_disk_images: self.beat_host_disk_images.clone(),
            last_disk_flushed_non_pc: self.last_disk_flushed_non_pc.clone(),
        }
    }

    pub(crate) fn restore_take_side_state(&mut self, snap: TakeSideStateSnapshot) {
        self.draft_disk_baselines = snap.draft_disk_baselines;
        self.beat_disk_baselines = snap.beat_disk_baselines;
        self.draft_pending_deletes = snap.draft_pending_deletes;
        self.draft_requested_scopes = snap.draft_requested_scopes;
        self.draft_hydrated_meta_conflicts = snap.draft_hydrated_meta_conflicts;
        self.beat_hydrated_meta_conflicts = snap.beat_hydrated_meta_conflicts;
        self.beat_host_disk_images = snap.beat_host_disk_images;
        self.last_disk_flushed_non_pc = snap.last_disk_flushed_non_pc;
    }

    /// Remove every ref-keyed side-state record for `ref_key` atomically.
    pub(crate) fn remove_take_side_state(&mut self, ref_key: &str) {
        self.draft_disk_baselines.remove(ref_key);
        self.draft_pending_deletes.remove(ref_key);
        self.draft_requested_scopes.remove(ref_key);
        self.draft_hydrated_meta_conflicts.remove(ref_key);
    }

    /// Walk the ancestor chain of `beat_id` from newest back toward (excluding) `main` to resolve
    /// the authoritative durable hydrated metadata conflict snapshot (`P0-01`, `P1-02`).
    ///
    /// Resolve the effective beat-anchored hydrated metadata conflict snapshot (distinguishing
    /// `None` = no provenance entry before `main_head`, `Some(vec![])` = explicit resolution
    /// tombstone, `Some(non_empty)` = active unresolved hydration conflicts).
    pub(crate) fn resolve_beat_hydrated_meta_conflicts_snapshot(
        &self,
        beat_id: &str,
    ) -> Option<Vec<crate::history_engine::CompositionConflict>> {
        let h = self.workspace.history();
        let main_head = h.live_beat_id();
        let mut seen: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
        let mut cursor = Some(beat_id.to_string());
        while let Some(bid) = cursor {
            if bid == main_head || !seen.insert(bid.clone()) {
                break;
            }
            if let Some(snapshot) = self.beat_hydrated_meta_conflicts.get(&bid) {
                return Some(snapshot.clone());
            }
            cursor = h.get_beat(&bid).and_then(|b| b.parent_id.clone());
        }
        None
    }

    /// Stops at the NEAREST beat that has an entry in `beat_hydrated_meta_conflicts` (including
    /// an explicit empty `Vec::new()` tombstone written when all conflicts were resolved), so
    /// resolving a conflict on a descendant beat NEVER resurrects older resolved conflicts!
    pub(crate) fn resolve_beat_hydrated_meta_conflicts(
        &self,
        beat_id: &str,
    ) -> Vec<crate::history_engine::CompositionConflict> {
        self.resolve_beat_hydrated_meta_conflicts_snapshot(beat_id)
            .unwrap_or_default()
    }

    /// M31/M32 (`P0-05`, `P0-02`): Synchronize ONLY `self.workspace`'s live metadata projection
    /// from a freshly merged `DotprojManifest` (leaving `Session` mirror fields untouched until
    /// disk + CAS publication irreversibly succeeds, so history rollback automatically reverts this!).
    pub(crate) fn sync_workspace_meta_from_manifest(
        &mut self,
        manifest: &crate::dotproj::DotprojManifest,
    ) {
        self.sync_workspace_meta_from_manifest_with_mode(manifest, false);
    }

    pub(crate) fn sync_workspace_meta_from_manifest_with_mode(
        &mut self,
        manifest: &crate::dotproj::DotprojManifest,
        preserve_redo_stack: bool,
    ) {
        let mut merged = live_draft::manifest_to_meta_projection(manifest);
        merged.last_style_id = self.workspace.meta().last_style_id.clone();
        if self.workspace.meta() != &merged {
            // M34/M35 (`P0-02`, `P1-03`): Capture complete effective host disk provenance
            // (`Published`, `PublishedDeleted`, AND `MemoryOnly`!) for the current beat BEFORE
            // minting a navigation/metadata sync beat, then transfer it onto the newly minted beat
            // (zero byte cloning via `Arc<[u8]>`) so subsequent Undo/Redo/Restore preserves exact
            // published bytes, deletion tombstones, AND memory-only nonpublication status!
            let current_beat_id = self.workspace.history().live_beat_id().to_string();
            let mut tracked_host_paths: std::collections::BTreeSet<String> = self
                .beat_host_disk_images
                .values()
                .flat_map(|m| m.keys().cloned())
                .collect();
            if let Some(beat) = self.workspace.history().get_beat(&current_beat_id) {
                for op in &beat.ops {
                    for p in op.touched_paths() {
                        if !p.starts_with("pc/") {
                            tracked_host_paths.insert(p.to_string());
                        }
                    }
                }
            }
            let effective_host_provenance: Vec<(String, HostDiskProvenance)> = tracked_host_paths
                .into_iter()
                .filter_map(|ws_path| {
                    self.resolve_host_disk_provenance(&current_beat_id, &ws_path)
                        .map(|prov| (ws_path, prov))
                })
                .collect();
            let inherited_baselines = self.beat_disk_baselines.get(&current_beat_id).cloned();

            if let Some((_replaced_id, new_beat_id)) = self
                .workspace
                .history_mut()
                .sync_live_meta_projection_with_mode(merged, preserve_redo_stack)
            {
                if !effective_host_provenance.is_empty() {
                    let entry = self.beat_host_disk_images.entry(new_beat_id.clone()).or_default();
                    for (ws_path, prov) in effective_host_provenance {
                        entry.insert(ws_path, prov);
                    }
                }
                if let Some(baselines) = inherited_baselines {
                    self.beat_disk_baselines
                        .entry(new_beat_id)
                        .or_insert(baselines);
                }
            }
        }
    }

    /// Synchronize BOTH `self.workspace` AND `Session` mirror fields after durable disk publication.
    pub(crate) fn sync_live_meta_from_manifest_with_mode(
        &mut self,
        manifest: &crate::dotproj::DotprojManifest,
        preserve_redo_stack: bool,
    ) {
        self.sync_workspace_meta_from_manifest_with_mode(manifest, preserve_redo_stack);
        self.restore_session_meta_from_workspace();
    }

    /// Restore `Session` mirror metadata fields from the authoritative `self.workspace.meta()`
    /// (called on every rollback exit as belt-and-suspenders against metadata projection drift).
    pub(crate) fn restore_session_meta_from_workspace(&mut self) {
        let current = self.workspace.meta().clone();
        self.apply_meta(&current);
    }

    /// M30 (`P0-03`): Parse a client/API `.pc` path into its canonical [`PcRelPath`] without
    /// redirecting a real `"pc/..."` directory path onto another configured directory!
    ///
    /// Rules for multi-dir projects (`pc_key_is_project_relative == true`, e.g. `dirs = ["pc", "ui"]`):
    /// - If `clean` ALREADY starts with a configured dir prefix (e.g. `"pc/ui/card.pc"` starts
    ///   with `"pc/"`): KEEP `clean` as-is unless it has an explicit workspace double-prefix
    ///   (`"pc/pc/..."`) that resolves to an existing workspace/disk path under `pc/<stripped>`
    ///   and NOT under `pc/<clean>`.
    /// - Only when `"pc"` is NOT a configured dir prefix and `stripped` matches a configured dir
    ///   (e.g. `dirs = ["src/a", "src/b"]`, input `"pc/src/a/card.pc"`) strip the single `"pc/"`
    ///   workspace namespace prefix.
    /// - Idempotent on every valid [`PcRelPath`]: normalizing an already-normalized path never
    ///   strips a second time!
    pub(crate) fn parse_pc_rel_path(&self, raw: &str) -> PcRelPath {
        let clean = raw.trim().trim_start_matches('/').replace('\\', "/");
        if clean.is_empty() {
            return PcRelPath(clean);
        }
        if !self.pc_key_is_project_relative {
            // M31 (`P0-04`): Even in single-directory projects, preserve a real nested `pc/`
            // subdirectory (`pc/card.pc` at workspace `pc/pc/card.pc`) whenever `pc/<clean>`
            // already exists in the workspace or on disk so `parse_pc_rel_path` stays idempotent
            // and never redirects `pc/card.pc` to `card.pc`!
            if let Some(stripped) = clean.strip_prefix("pc/") {
                let clean_ws = format!("pc/{clean}");
                let exists_as_clean = self.workspace.read_text(&clean_ws).is_some()
                    || self
                        .pc_disk_base_dir()
                        .is_some_and(|b| b.join(&clean).exists());
                if exists_as_clean {
                    return PcRelPath(clean);
                }
                return PcRelPath(stripped.to_string());
            }
            return PcRelPath(clean);
        }
        if let Some(stripped) = clean.strip_prefix("pc/") {
            let prefixes: Vec<String> = self
                .pc_disk_base_dir()
                .map(|base| {
                    let canon_base = SessionStore::canonical_or_absolute(&base);
                    self.pc_allowed_dirs
                        .iter()
                        .filter_map(|d| {
                            let cd = SessionStore::canonical_or_absolute(d);
                            cd.strip_prefix(&canon_base)
                                .ok()
                                .map(|rel| rel.to_string_lossy().replace('\\', "/"))
                                .filter(|s| !s.is_empty())
                        })
                        .collect()
                })
                .unwrap_or_default();
            let clean_matches_dir = prefixes
                .iter()
                .any(|p| clean.starts_with(&format!("{p}/")));
            if clean_matches_dir {
                // Explicit workspace-form `"pc/pc/..."` passed to a legacy API: strip EXACTLY ONE
                // `"pc/"` only when `stripped` ALSO starts with `"pc/"` and targets an existing
                // workspace/disk file that does not exist under `"pc/{clean}"`.
                if stripped.starts_with("pc/") {
                    let clean_ws = format!("pc/{clean}");
                    let stripped_ws = format!("pc/{stripped}");
                    let exists_as_clean = self.workspace.read_text(&clean_ws).is_some()
                        || self
                            .pc_disk_base_dir()
                            .is_some_and(|b| b.join(&clean).exists());
                    let exists_as_stripped = self.workspace.read_text(&stripped_ws).is_some()
                        || self
                            .pc_disk_base_dir()
                            .is_some_and(|b| b.join(stripped).exists());
                    if !exists_as_clean && exists_as_stripped {
                        return PcRelPath(stripped.to_string());
                    }
                }
                return PcRelPath(clean);
            }
            let stripped_matches_dir = prefixes
                .iter()
                .any(|p| stripped.starts_with(&format!("{p}/")));
            if stripped_matches_dir {
                return PcRelPath(stripped.to_string());
            }
            if prefixes.iter().any(|p| p == "pc") {
                return PcRelPath(clean);
            }
            return PcRelPath(stripped.to_string());
        }
        PcRelPath(clean)
    }

    /// Convert a known workspace-namespaced `"pc/<rel>"` path into its [`PcRelPath`] by stripping
    /// EXACTLY ONE leading `"pc/"` (never guessing).
    pub(crate) fn pc_rel_from_workspace_path(&self, ws_path: &str) -> Result<PcRelPath, String> {
        let clean = ws_path.trim().trim_start_matches('/').replace('\\', "/");
        if let Some(rel) = clean.strip_prefix("pc/") {
            if rel.is_empty() {
                return Err(format!("Invalid empty workspace .pc path \"{ws_path}\"."));
            }
            return Ok(WorkspacePcPath(clean).to_pc_rel());
        }
        Err(format!(
            "Expected workspace-namespaced `pc/...` path, got \"{ws_path}\"."
        ))
    }

    /// M27/M30 (`P0-03`): Canonical string view of [`Session::parse_pc_rel_path`].
    pub(crate) fn normalize_pc_rel(&self, raw: &str) -> String {
        self.parse_pc_rel_path(raw).into_string()
    }

    /// M33 (`P0-02`): Canonicalize every client-supplied `StateOp::Pc*` path ONCE BEFORE conflict,
    /// lock, or lease admission so reconciler `FieldPath` checks and `commit_validated_state_ops`
    /// always agree on the exact target file (eliminating alias bypasses such as `pc/card.pc` vs
    /// root `card.pc`). Already-canonical replay batches (Undo/Redo/Revert/Deferred) skip this!
    pub(crate) fn canonicalize_state_op_pc_paths(&self, ops: Vec<StateOp>) -> Vec<StateOp> {
        ops.into_iter()
            .map(|op| match op {
                StateOp::Pc { path, op } => StateOp::Pc {
                    path: self.normalize_pc_rel(&path),
                    op,
                },
                StateOp::PcReplace { path, content } => StateOp::PcReplace {
                    path: self.normalize_pc_rel(&path),
                    content,
                },
                StateOp::PcRemove { path } => StateOp::PcRemove {
                    path: self.normalize_pc_rel(&path),
                },
                other => other,
            })
            .collect()
    }

    /// M27 (`P1-8`): Single canonical disk admission gate for `.pc` files across watcher and
    /// `live_draft_sync_disk_pc`: requires `.pc` extension, rejects traversal, confines to
    /// `pc_disk_base_dir`, `pc_allowed_dirs` (when configured), and server `allowed_roots`.
    pub(crate) fn validate_pc_disk_admission(
        &self,
        rel: &str,
        allowed_roots: &[PathBuf],
    ) -> Result<Option<PathBuf>, String> {
        let rel_path = Path::new(rel);
        if rel.is_empty()
            || rel_path.is_absolute()
            || has_parent_dir_component(rel_path)
            || rel_path.extension().and_then(OsStr::to_str) != Some("pc")
        {
            return Err(format!("Invalid .pc path \"{rel}\"."));
        }
        if self.is_archive_session() {
            return Ok(None);
        }
        let Some(pc_base) = self.pc_disk_base_dir() else {
            return Ok(None);
        };
        let full = pc_base.join(rel);
        // M29 (`P1-07`): Reject symlink leaves BEFORE canonicalizing so a `.pc` symlink pointing
        // to an arbitrary file (e.g. `secret.txt` or `.env`) inside the same root can never be
        // admitted, read, or overwritten through canonicalized path resolution!
        if let Ok(meta) = std::fs::symlink_metadata(&full) {
            if meta.file_type().is_symlink() {
                return Err(format!("Refusing symlink .pc path \"{rel}\"."));
            }
        }
        let Some(leaf_name) = full.file_name() else {
            return Err(format!("Invalid .pc path \"{rel}\"."));
        };
        let parent = full.parent().unwrap_or(pc_base.as_path());
        let canon_base = SessionStore::canonical_or_absolute(&pc_base);
        let canon_parent = SessionStore::canonical_or_absolute(parent);
        let safe_full = canon_parent.join(leaf_name);
        if !safe_full.starts_with(&canon_base) {
            return Err(format!("Path \"{rel}\" escapes project pc directory."));
        }
        if !self.pc_allowed_dirs.is_empty() {
            let inside_configured = self.pc_allowed_dirs.iter().any(|d| {
                let cd = SessionStore::canonical_or_absolute(d);
                safe_full.starts_with(&cd)
            });
            if !inside_configured {
                return Err(format!(
                    "Path \"{rel}\" is outside configured paperclip.dirs."
                ));
            }
        }
        if !allowed_roots.is_empty()
            && !allowed_roots
                .iter()
                .any(|r| safe_full.starts_with(&SessionStore::canonical_or_absolute(r)))
        {
            return Err(format!("Path \"{rel}\" is outside allowed workspace roots."));
        }
        Ok(Some(safe_full))
    }

    /// Canonical base directory for resolving `pc/<rel>` keys onto real filesystem paths.
    /// Shared across single-file `.pc` sessions (`pc_root_dir` = `common_root`), project folders,
    /// regeneration, disk sync, and Keep disk writes.
    pub(crate) fn pc_disk_base_dir(&self) -> Option<PathBuf> {
        if let Some(ref pc_root) = self.pc_root_dir {
            return Some(pc_root.clone());
        }
        if !self.pc_key_is_project_relative && self.pc_allowed_dirs.len() == 1 {
            return Some(self.pc_allowed_dirs[0].clone());
        }
        let sp = self.source_path.as_ref().or(self.project_root.as_ref())?;
        if sp.is_dir() {
            if sp.join("project.json").is_file() || sp.join("pc").is_dir() {
                Some(sp.join("pc"))
            } else {
                Some(sp.clone())
            }
        } else {
            // Archive files (`.dotproj`, `.dotwork`) do NOT map `pc/*` to loose files in their
            // parent directory; only directory projects and single-file `.pc` sessions (`pc_root_dir`)
            // have a canonical loose `.pc` disk base directory.
            None
        }
    }

    /// Canonical filesystem anchor used to key `~/.dotwork/history/<hash>/live-draft/`.
    /// Single-file `.pc` sessions AND archive-file sessions (`.dotproj` / `.dotwork`) key on their
    /// own `source_path` so sibling files inside one folder/repo NEVER share a draft store; folder
    /// projects key on `project_root`.
    pub(crate) fn draft_persist_anchor(&self) -> Option<&Path> {
        if self.is_inline_archive {
            return None;
        }
        if self.pc_root_dir.is_some()
            || self
                .source_path
                .as_ref()
                .is_some_and(|p| !p.is_dir() && p.extension().is_some())
        {
            return self.source_path.as_deref().or(self.project_root.as_deref());
        }
        self.project_root.as_deref().or(self.source_path.as_deref())
    }

    pub(crate) fn prepare_pc_disk_ops(
        &self,
        written: &[(String, String)],
        removed: &[String],
        allowed_roots: &[PathBuf],
    ) -> Result<(Vec<DiskBatchOp>, Vec<(String, String)>, Vec<String>, Vec<String>), String> {
        if written.is_empty() && removed.is_empty() {
            return Ok((Vec::new(), Vec::new(), Vec::new(), Vec::new()));
        }
        let Some(sp) = self.source_path.clone() else {
            return Ok((Vec::new(), Vec::new(), Vec::new(), Vec::new()));
        };
        // Archive files (`.dotproj`, `.dotwork`) do NOT persist loose `.pc` files into their
        // parent folder — only directory projects and single-file `.pc` sessions (`pc_root_dir`)
        // write loose `.pc` files to disk!
        if self.is_archive_session() {
            return Ok((Vec::new(), Vec::new(), Vec::new(), Vec::new()));
        }
        let path_allowed = |p: &Path| {
            if allowed_roots.is_empty() {
                return true;
            }
            let resolved = SessionStore::canonical_or_absolute(p);
            allowed_roots
                .iter()
                .any(|root| resolved.starts_with(&SessionStore::canonical_or_absolute(root)))
        };
        if !path_allowed(&sp) {
            return Err(format!(
                "Refusing to persist .pc changes outside allowed workspace roots: {}",
                sp.display()
            ));
        }
        // M28 (`P1-03`): All `.pc` path safety & configured-dir admission runs through `validate_pc_disk_admission`.

        let mut ops: Vec<DiskBatchOp> = Vec::new();
        let mut persisted_written: Vec<(String, String)> = Vec::new();
        let mut persisted_removed: Vec<String> = Vec::new();
        let mut persisted_paths: Vec<String> = Vec::new();

        let Some(base) = self.pc_disk_base_dir() else {
            return Err(format!(
                "Refusing to persist .pc changes: session `{}` has no canonical .pc disk root.",
                sp.display()
            ));
        };
        if !path_allowed(&base) {
            return Err(format!(
                "Refusing to persist .pc directory outside allowed roots: {}",
                base.display()
            ));
        }
        for (clean, content) in written {
            let Some(dst) = self.validate_pc_disk_admission(clean, allowed_roots)? else {
                continue;
            };
            ops.push(DiskBatchOp::Write {
                dst,
                bytes: content.as_bytes().to_vec(),
            });
            persisted_written.push((clean.clone(), content.clone()));
            persisted_paths.push(clean.clone());
        }
        for clean in removed {
            let Some(dst) = self.validate_pc_disk_admission(clean, allowed_roots)? else {
                continue;
            };
            match std::fs::symlink_metadata(&dst) {
                Ok(m) if m.is_file() => ops.push(DiskBatchOp::Remove { dst }),
                Ok(_) => {
                    return Err(format!(
                        "Refusing to remove non-regular .pc path: {}",
                        dst.display()
                    ));
                }
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => {
                    return Err(format!(
                        "Failed to inspect .pc path {} before removal: {e}",
                        dst.display()
                    ));
                }
            }
            persisted_removed.push(clean.clone());
            persisted_paths.push(clean.clone());
        }
        Ok((ops, persisted_written, persisted_removed, persisted_paths))
    }

    pub(crate) fn record_persisted_pc_flush(
        &mut self,
        persisted_written: &[(String, String)],
        persisted_removed: &[String],
    ) {
        // Update `last_flushed_disk_pc` ONLY AFTER filesystem writes/deletions succeeded.
        let now_ms = now_epoch_ms();
        const BURST_WINDOW_MS: u64 = 15_000;
        for (clean, content) in persisted_written {
            let prev_source = match self.last_flushed_disk_pc.get(clean) {
                Some(prev)
                    if prev.flushed_at_ms > 0
                        && now_ms.saturating_sub(prev.flushed_at_ms) <= BURST_WINDOW_MS
                        && prev.prev_source.is_some() =>
                {
                    prev.prev_source.clone()
                }
                Some(prev) if prev.source != *content => Some(prev.source.clone()),
                _ => self.find_pc_in_current_incarnation(clean, |r, s| r < self.rev && s != content),
            };
            self.last_flushed_disk_pc.insert(
                clean.clone(),
                DiskFlushedSnapshot {
                    rev: self.rev,
                    sha256: sha256_hex(content.as_bytes()),
                    source: content.clone(),
                    flushed_at_ms: now_ms,
                    prev_source,
                },
            );
        }
        for clean in persisted_removed {
            self.last_flushed_disk_pc.remove(clean);
        }
        // M32 (`P1-08`): Keep watcher `.pc` baselines & deep-file probe subscriptions synchronized
        // across EVERY internal `.pc` disk flush path (`write_pc_file`, `apply_workspace_transaction`,
        // `flush_workspace_diff_to_disk`, and `live_draft_save`).
        if !self.is_archive_session() {
            for (clean, _) in persisted_written {
                self.watched_disk_pc_rels.insert(clean.clone());
                self.admitted_deep_disk_pc_rels.insert(clean.clone());
            }
            for clean in persisted_removed {
                self.watched_disk_pc_rels.remove(clean);
            }
        }
    }

    /// Prune beat-keyed session maps (`beat_disk_baselines`, `beat_host_disk_images`,
    /// `beat_hydrated_meta_conflicts`) of beat IDs that were removed by history compaction so
    /// memory remains strictly bounded (`P1-8`, `P1-05`).
    pub(crate) fn prune_compacted_beat_maps(&mut self) {
        let h = self.workspace.history();
        self.beat_disk_baselines
            .retain(|beat_id, _| h.get_beat(beat_id).is_some());
        self.beat_host_disk_images
            .retain(|beat_id, _| h.get_beat(beat_id).is_some());
        self.beat_hydrated_meta_conflicts
            .retain(|beat_id, _| h.get_beat(beat_id).is_some());
    }

    /// M34 (`P1-03`): Commit a workspace transaction while routing any threshold auto-compaction
    /// strictly through [`Self::maybe_auto_compact_and_prune`] so session-owned provenance
    /// (`beat_hydrated_meta_conflicts`, `beat_host_disk_images`) is NEVER lost on auto-compaction!
    pub(crate) fn commit_workspace_preserving_provenance(
        &mut self,
        tx: WorkspaceTransaction,
    ) -> Result<TransactionCommit, String> {
        self.workspace.history_mut().begin_deferred_compaction();
        let res = self.workspace.commit(tx);
        self.maybe_auto_compact_and_prune();
        res
    }

    /// Run deferred auto-compaction and prune stale beat-keyed session maps (`P1-8`), transferring
    /// effective host disk-image provenance (`P1-15`) AND effective hydrated conflict provenance /
    /// resolution tombstones (`P1-05`) onto surviving boundary beats BEFORE pruning dropped ancestors!
    pub(crate) fn maybe_auto_compact_and_prune(&mut self) {
        self.compact_history_preserving_provenance_inner(None);
    }

    /// Explicitly compact history keeping at most `keep_unprotected` unprotected beats while
    /// preserving all host disk-image and hydrated conflict provenance on surviving boundaries.
    pub(crate) fn compact_history_preserving_provenance(&mut self, keep_unprotected: usize) -> usize {
        self.compact_history_preserving_provenance_inner(Some(keep_unprotected))
    }

    fn compact_history_preserving_provenance_inner(
        &mut self,
        explicit_keep_unprotected: Option<usize>,
    ) -> usize {
        // M35 (`P2-03`): Cheap O(1) short-circuit on ordinary commits below the compaction
        // threshold — never scan the undo stack or conflict ancestry when no compaction will run!
        if explicit_keep_unprotected.is_none() && !self.workspace.history().needs_auto_compact() {
            self.workspace.history_mut().end_deferred_compaction();
            return 0;
        }
        // M27/M35 (`P1-15`, `P1-03`): Capture complete effective host disk provenance
        // (`Published`, `PublishedDeleted`, AND `MemoryOnly`!) across undo-stack beats BEFORE
        // compaction removes intermediate beats and recomputes surviving beats' `ops`, keeping
        // shared `Arc<[u8]>` ownership with zero byte-vector copies (`P2-03`).
        let mut tracked_host_paths: std::collections::BTreeSet<String> = self
            .beat_host_disk_images
            .values()
            .flat_map(|m| m.keys().cloned())
            .collect();
        let stack_ids: Vec<String> = self.workspace.history().undo_stack().to_vec();
        {
            let h = self.workspace.history();
            for beat_id in &stack_ids {
                if let Some(beat) = h.get_beat(beat_id) {
                    for op in &beat.ops {
                        for p in op.touched_paths() {
                            if !p.starts_with("pc/") {
                                tracked_host_paths.insert(p.to_string());
                            }
                        }
                    }
                }
            }
        }
        let mut pre_compact_effective: Vec<(String, String, HostDiskProvenance)> = Vec::new();
        if !tracked_host_paths.is_empty() {
            for beat_id in &stack_ids {
                for ws_path in &tracked_host_paths {
                    if self
                        .beat_host_disk_images
                        .get(beat_id)
                        .is_some_and(|m| m.contains_key(ws_path))
                    {
                        continue;
                    }
                    if let Some(prov) = self.resolve_host_disk_provenance(beat_id, ws_path) {
                        pre_compact_effective.push((beat_id.clone(), ws_path.clone(), prov));
                    }
                }
            }
        }
        // M33 (`P1-05`): Capture effective hydrated conflict provenance (including empty `vec![]`
        // resolution tombstones!) for every beat BEFORE compaction removes intermediate ancestors!
        let mut pre_compact_conflicts: Vec<(
            String,
            Vec<crate::history_engine::CompositionConflict>,
        )> = Vec::new();
        if !self.beat_hydrated_meta_conflicts.is_empty() {
            let all_ids: Vec<String> = self
                .workspace
                .history()
                .beats()
                .iter()
                .map(|b| b.id.clone())
                .collect();
            for bid in all_ids {
                if self.beat_hydrated_meta_conflicts.contains_key(&bid) {
                    continue;
                }
                if let Some(snap) = self.resolve_beat_hydrated_meta_conflicts_snapshot(&bid) {
                    pre_compact_conflicts.push((bid, snap));
                }
            }
        }
        let prev_beat_count = self.workspace.history().beats().len();
        if let Some(keep) = explicit_keep_unprotected {
            let _ = self.workspace.history_mut().compact(keep);
        } else {
            self.workspace.history_mut().maybe_auto_compact();
        }
        let removed = prev_beat_count.saturating_sub(self.workspace.history().beats().len());
        let compacted = removed > 0;
        if compacted && !pre_compact_effective.is_empty() {
            // M35 (`P1-04`): Compare EVERY surviving beat's post-compaction resolution against its
            // pre-compaction captured HostDiskProvenance and materialize ANY difference (covering
            // beats sitting behind a surviving bookmarked `MemoryOnly` checkpoint too!).
            for (beat_id, ws_path, prov) in pre_compact_effective {
                if self.workspace.history().get_beat(&beat_id).is_none() {
                    continue;
                }
                let post_prov = self.resolve_host_disk_provenance(&beat_id, &ws_path);
                if post_prov.as_ref() != Some(&prov) {
                    self.beat_host_disk_images
                        .entry(beat_id)
                        .or_default()
                        .insert(ws_path, prov);
                }
            }
        }
        // M33 (`P1-05`): Materialize effective hydrated conflict snapshots (and empty resolution
        // tombstones) onto surviving boundary beats whose ancestors were compacted away BEFORE
        // pruning dropped beats from `beat_hydrated_meta_conflicts`!
        if compacted && !pre_compact_conflicts.is_empty() {
            let surviving_boundaries: Vec<(String, Vec<crate::history_engine::CompositionConflict>)> = {
                let h = self.workspace.history();
                pre_compact_conflicts
                    .into_iter()
                    .filter(|(bid, _)| {
                        h.get_beat(bid).is_some_and(|b| {
                            !b.compacted_ancestors.is_empty() || b.compacted_parent_hops > 0
                        })
                    })
                    .collect()
            };
            for (bid, snap) in surviving_boundaries {
                self.beat_hydrated_meta_conflicts
                    .entry(bid)
                    .or_insert(snap);
            }
        }
        self.prune_compacted_beat_maps();
        removed
    }

    /// M35 (`P1-03`): Resolve the explicit [`HostDiskProvenance`] for a non-`.pc` path at
    /// `target_beat_id` (distinguishing `Published`, `PublishedDeleted`, `MemoryOnly`, and
    /// `None` = no published lineage) without copying byte buffers.
    pub(crate) fn resolve_host_disk_provenance(
        &self,
        target_beat_id: &str,
        ws_path: &str,
    ) -> Option<HostDiskProvenance> {
        if let Some(prov) = self
            .beat_host_disk_images
            .get(target_beat_id)
            .and_then(|m| m.get(ws_path))
        {
            return Some(prov.clone());
        }
        let h = self.workspace.history();
        // If `target_beat_id` itself directly modified `ws_path` without recording a published
        // disk image, it was a memory-only edit (`write_code_file`) — preserve `MemoryOnly`!
        if let Some(beat) = h.get_beat(target_beat_id) {
            let beat_touched_path = beat
                .ops
                .iter()
                .any(|op| op.touched_paths().iter().any(|p| *p == ws_path));
            if beat_touched_path {
                return Some(HostDiskProvenance::MemoryOnly);
            }
        }
        // Otherwise walk backwards on `main`'s undo stack from `target_beat_id` to find the
        // nearest beat with a published disk image for `ws_path` (skipping `MemoryOnly` markers
        // on earlier beats because memory-only edits did not alter disk state for later beats).
        let stack = h.undo_stack();
        if let Some(pos) = stack.iter().rposition(|id| id == target_beat_id) {
            for earlier_id in stack[..pos].iter().rev() {
                if let Some(prov) = self
                    .beat_host_disk_images
                    .get(earlier_id)
                    .and_then(|m| m.get(ws_path))
                {
                    if !matches!(prov, HostDiskProvenance::MemoryOnly) {
                        return Some(prov.clone());
                    }
                }
            }
        }
        None
    }

    /// Resolve the published disk state (`Some((dst, Some(bytes)))` = file bytes, `Some((dst, None))`
    /// = missing/deleted) for a non-`.pc` path at `target_beat_id`. Returns `None` if
    /// `target_beat_id` is `MemoryOnly` (never published to disk) or has no published disk lineage.
    pub(crate) fn resolve_published_non_pc_disk_image(
        &self,
        target_beat_id: &str,
        ws_path: &str,
    ) -> Option<(PathBuf, Option<Vec<u8>>)> {
        match self.resolve_host_disk_provenance(target_beat_id, ws_path) {
            Some(HostDiskProvenance::Published { dst, bytes }) => {
                Some((dst, Some(bytes.to_vec())))
            }
            Some(HostDiskProvenance::PublishedDeleted { dst }) => Some((dst, None)),
            Some(HostDiskProvenance::MemoryOnly) | None => None,
        }
    }

    /// Compute the complete set of workspace paths affected by navigating `prev_beat_id -> current
    /// live beat`: the UNION of workspace tree differences (`tree_changed_paths`) AND any published
    /// non-`.pc` path whose disk image differs between `prev_beat_id` and `target_beat_id` (e.g.,
    /// direct Restore from a deletion beat back to an initial unloaded beat where both trees omit
    /// the path!).
    pub(crate) fn collect_nav_changed_paths(
        &self,
        prev_beat_id: &str,
        tree_changed_paths: &[String],
    ) -> Vec<String> {
        let live_view = self.workspace.history().live_view();
        let is_immutable = |ws_path: &str| {
            live_view
                .effective_doc_ref(ws_path)
                .map(|d| d.retention)
                == Some(RetentionPolicy::ImmutableSource)
        };
        let mut union: std::collections::BTreeSet<String> = tree_changed_paths
            .iter()
            .filter(|p| !is_immutable(p))
            .cloned()
            .collect();
        let target_beat_id = self.workspace.history().live_beat_id();
        for ws_path in self.last_disk_flushed_non_pc.keys() {
            // P0.3: Never schedule disk removal or overwrite of an `ImmutableSource` document
            // during history navigation (Undo/Redo/Restore)!
            if is_immutable(ws_path) {
                continue;
            }
            let prev_img = self.resolve_published_non_pc_disk_image(prev_beat_id, ws_path);
            let next_img = self.resolve_published_non_pc_disk_image(target_beat_id, ws_path);
            if prev_img != next_img {
                union.insert(ws_path.clone());
            }
        }
        union.into_iter().collect()
    }

    /// Persist any `pc/*` and previously published non-`.pc` paths touched by a history
    /// undo/redo/restore back to disk in ONE atomic, crash-recoverable batch (including paired
    /// `.pc.tsx`/`.pc.css` companion regeneration and removal), keeping `pc_rev_history`,
    /// `recent_studio_pc_hashes` (echo suppression), `last_flushed_disk_pc`, and
    /// `last_disk_flushed_non_pc` in sync with disk.
    pub(crate) fn persist_changed_workspace_pc_to_disk_checked(
        &mut self,
        changed_paths: &[String],
        allowed_roots: &[PathBuf],
        expected_prior_fps: Option<&BTreeMap<PathBuf, String>>,
        pre_mutation_tree_sha: &str,
        pre_meta: Option<&crate::workspace_store::ProjectMetaState>,
        held_persist_lock: Option<&crate::history_engine::persist::PersistDirLock>,
    ) -> Result<(Vec<String>, Option<String>), String> {
        self.persist_changed_workspace_pc_to_disk_inner(
            changed_paths,
            allowed_roots,
            expected_prior_fps,
            pre_mutation_tree_sha,
            pre_meta,
            None,
            held_persist_lock,
            false,
        )
    }

    /// M33 (`P0-03`) + Clean-break (`P0-01`) + Audit P1-6: Two-phase navigation-aware disk
    /// persistence for global Undo / Redo / Restore! Stages host files under `PreparedDiskTxCommit`
    /// with a `DiskTxCasCommitMarker` so the caller can atomically persist CAS `head.json` BEFORE
    /// finalizing `disk-tx/pending.json`, rolling back host files cleanly if CAS head persistence
    /// fails before rename!
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn persist_changed_workspace_pc_to_disk_for_navigation_two_phase(
        &mut self,
        changed_paths: &[String],
        allowed_roots: &[PathBuf],
        expected_prior_fps: Option<&BTreeMap<PathBuf, String>>,
        pre_mutation_tree_sha: &str,
        from_beat_id: &str,
        held_persist_lock: Option<&crate::history_engine::persist::PersistDirLock>,
        cas_commit_marker: Option<DiskTxCasCommitMarker>,
    ) -> Result<(PreparedNavDiskCommit, Option<PreparedDiskTxCommit>), String> {
        let target_beat_id = self.workspace.history().live_beat_id().to_string();
        let (nav_pre, nav_post) = self
            .workspace
            .history()
            .navigation_meta_transition(from_beat_id, &target_beat_id);
        self.persist_changed_workspace_pc_to_disk_two_phase_inner(
            changed_paths,
            allowed_roots,
            expected_prior_fps,
            pre_mutation_tree_sha,
            Some(&nav_pre),
            Some(&nav_post),
            held_persist_lock,
            true,
            cas_commit_marker,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn persist_changed_workspace_pc_to_disk_inner(
        &mut self,
        changed_paths: &[String],
        allowed_roots: &[PathBuf],
        expected_prior_fps: Option<&BTreeMap<PathBuf, String>>,
        pre_mutation_tree_sha: &str,
        pre_meta: Option<&crate::workspace_store::ProjectMetaState>,
        explicit_post_meta: Option<&crate::workspace_store::ProjectMetaState>,
        held_persist_lock: Option<&crate::history_engine::persist::PersistDirLock>,
        preserve_redo_stack: bool,
    ) -> Result<(Vec<String>, Option<String>), String> {
        let (prepared, disk_guard_opt) = self.persist_changed_workspace_pc_to_disk_two_phase_inner(
            changed_paths,
            allowed_roots,
            expected_prior_fps,
            pre_mutation_tree_sha,
            pre_meta,
            explicit_post_meta,
            held_persist_lock,
            preserve_redo_stack,
            None,
        )?;
        let durability_warning = if let Some(guard) = disk_guard_opt {
            guard.finalize_disk_only()?
        } else {
            None
        };
        let persisted_pc = prepared.commit_session_trackers(self);
        Ok((persisted_pc, durability_warning))
    }

    #[allow(clippy::too_many_arguments)]
    fn persist_changed_workspace_pc_to_disk_two_phase_inner(
        &mut self,
        changed_paths: &[String],
        allowed_roots: &[PathBuf],
        expected_prior_fps: Option<&BTreeMap<PathBuf, String>>,
        pre_mutation_tree_sha: &str,
        pre_meta: Option<&crate::workspace_store::ProjectMetaState>,
        explicit_post_meta: Option<&crate::workspace_store::ProjectMetaState>,
        held_persist_lock: Option<&crate::history_engine::persist::PersistDirLock>,
        preserve_redo_stack: bool,
        cas_commit_marker: Option<DiskTxCasCommitMarker>,
    ) -> Result<(PreparedNavDiskCommit, Option<PreparedDiskTxCommit>), String> {
        if self.is_archive_session() {
            let archive_clean: Vec<String> = changed_paths
                .iter()
                .filter_map(|p| p.strip_prefix("pc/").map(str::to_string))
                .collect();
            if !archive_clean.is_empty() {
                self.snapshot_pc_files_at_current_rev(&archive_clean);
            }
            return Ok((PreparedNavDiskCommit::empty(preserve_redo_stack), None));
        }
        let mut written: Vec<(String, String)> = Vec::new();
        let mut removed: Vec<String> = Vec::new();
        let mut touched_clean: Vec<String> = Vec::new();
        let mut non_pc_writes: Vec<(String, PathBuf, Option<Vec<u8>>)> = Vec::new();
        let target_beat_id = self.workspace.history().live_beat_id().to_string();
        let canon_root = self
            .project_root
            .as_ref()
            .map(|r| SessionStore::canonical_or_absolute(r));

        {
            let live_view = self.workspace.history().live_view();
            for full in changed_paths {
                if live_view.effective_doc_ref(full).map(|d| d.retention)
                    == Some(RetentionPolicy::ImmutableSource)
                {
                    continue;
                }
                if let Some(clean) = full.strip_prefix("pc/") {
                    let clean = clean.to_string();
                    touched_clean.push(clean.clone());
                    if live_view.effective_doc_ref(full).is_none() {
                        removed.push(clean);
                    } else if let Some(text) = live_view.read_text(full) {
                        written.push((clean, text));
                    } else {
                        return Err(format!(
                            "Refusing to persist non-UTF-8 Paperclip document `{full}`."
                        ));
                    }
                } else if live_draft::is_publishable_non_pc_path(full) {
                    if !self.last_disk_flushed_non_pc.contains_key(full) {
                        continue;
                    }
                    let Some((dst, target_disk_opt)) =
                        self.resolve_published_non_pc_disk_image(&target_beat_id, full)
                    else {
                        continue;
                    };
                    let canon_dst = SessionStore::canonical_or_absolute(&dst);
                    let inside_root = canon_root
                        .as_ref()
                        .is_some_and(|cr| canon_dst.starts_with(cr))
                        || (full.starts_with("engines/")
                            && self.engines_root_dir.as_ref().is_some_and(|er| {
                                canon_dst.starts_with(&SessionStore::canonical_or_absolute(er))
                            }));
                    let allowed = inside_root
                        && (allowed_roots.is_empty()
                            || allowed_roots.iter().any(|r| {
                                canon_dst.starts_with(&SessionStore::canonical_or_absolute(r))
                            }));
                    if !allowed {
                        return Err(format!(
                            "Refusing to persist `{full}` outside project/allowed roots."
                        ));
                    }
                    non_pc_writes.push((full.clone(), dst, target_disk_opt));
                }
            }
        }
        let post_meta = if let Some(explicit) = explicit_post_meta {
            explicit.clone()
        } else if preserve_redo_stack {
            self.workspace
                .history()
                .historical_meta_for_navigation(&target_beat_id)
                .cloned()
                .unwrap_or_else(|| {
                    self.workspace
                        .history()
                        .live_view()
                        .tree_snapshot()
                        .meta
                        .clone()
                })
        } else {
            self.workspace
                .history()
                .live_view()
                .tree_snapshot()
                .meta
                .clone()
        };
        let proj_meta_planned = if let Some(pre_m) = pre_meta {
            live_draft::prepare_project_json_meta_disk_op_with_mode(
                self,
                pre_m,
                &post_meta,
                allowed_roots,
                preserve_redo_stack,
            )?
        } else {
            None
        };
        if written.is_empty()
            && removed.is_empty()
            && non_pc_writes.is_empty()
            && proj_meta_planned.is_none()
        {
            return Ok((PreparedNavDiskCommit::empty(preserve_redo_stack), None));
        }
        let (mut batch_ops, persisted_written, persisted_removed, persisted_pc) =
            self.prepare_pc_disk_ops(&written, &removed, allowed_roots)?;
        let (companion_ops, removed_companions, restored_companions, companion_expected_fps) =
            live_draft::prepare_companion_disk_ops(
                self,
                &written,
                &removed,
                None,
                allowed_roots,
                pre_mutation_tree_sha,
            )?;
        batch_ops.extend(companion_ops);
        for (_, dst, maybe_bytes) in &non_pc_writes {
            match maybe_bytes {
                Some(bytes) => batch_ops.push(DiskBatchOp::Write {
                    dst: dst.clone(),
                    bytes: bytes.clone(),
                }),
                None => batch_ops.push(DiskBatchOp::Remove { dst: dst.clone() }),
            }
        }
        let mut flushed_project_manifest: Option<(crate::dotproj::DotprojManifest, String)> = None;
        let mut proj_meta_prior: Option<(PathBuf, String)> = None;
        if let Some(planned) = proj_meta_planned {
            if let Some((op, canon_manifest, prior_fp)) = planned.disk_op {
                batch_ops.push(op);
                proj_meta_prior = Some((canon_manifest, prior_fp));
            }
            flushed_project_manifest = Some((planned.next_manifest, planned.next_fp));
        }
        let merged_expected_fps = if expected_prior_fps.is_some()
            || !companion_expected_fps.is_empty()
            || proj_meta_prior.is_some()
        {
            let mut m = expected_prior_fps.cloned().unwrap_or_default();
            for (k, v) in &companion_expected_fps {
                m.entry(k.clone()).or_insert_with(|| v.clone());
            }
            if let Some((canon_manifest, prior_fp)) = &proj_meta_prior {
                m.entry(canon_manifest.clone())
                    .or_insert_with(|| prior_fp.clone());
            }
            Some(m)
        } else {
            None
        };
        let tx_dir = self
            .draft_persist_anchor()
            .map(|root| live_draft::live_draft_persist_dir(root).join("disk-tx"));
        let tx_journal = match (tx_dir.as_deref(), held_persist_lock) {
            (Some(dir), Some(lock)) => Some((dir, lock)),
            (Some(_), None) if !batch_ops.is_empty() => {
                return Err(
                    "Internal error: journaled workspace disk persistence requires a held PersistDirLock."
                        .to_string(),
                );
            }
            _ => None,
        };
        let disk_guard_opt = if batch_ops.is_empty() {
            None
        } else {
            Some(apply_disk_batch_atomic_two_phase(
                &batch_ops,
                tx_journal,
                merged_expected_fps.as_ref(),
                cas_commit_marker,
            )?)
        };
        let prepared = PreparedNavDiskCommit {
            preserve_redo_stack,
            written,
            removed,
            touched_clean,
            persisted_written,
            persisted_removed,
            persisted_pc,
            non_pc_writes,
            batch_ops,
            removed_companions,
            restored_companions,
            flushed_project_manifest,
        };
        Ok((prepared, disk_guard_opt))
    }

    /// Record updated companion fingerprints into `tracked_companion_disk_fps` after a disk batch
    /// succeeds, so subsequent updates detect any post-flush manual edits to `.pc.tsx`/`.pc.css`.
    pub(crate) fn last_style_id(&self) -> Option<&str> {
        self.last_style_id.as_deref()
    }

    pub(crate) fn set_last_style_id(&mut self, id: Option<String>) {
        self.last_style_id = id;
    }

    pub(crate) fn record_persisted_companion_fps(&mut self, ops: &[DiskBatchOp]) {
        for op in ops {
            match op {
                DiskBatchOp::Write { dst, bytes } => {
                    let s = dst.to_string_lossy();
                    if s.ends_with(".pc.tsx") || s.ends_with(".pc.css") {
                        self.tracked_companion_disk_fps.insert(
                            SessionStore::canonical_or_absolute(dst),
                            sha256_hex(bytes),
                        );
                    }
                }
                DiskBatchOp::Remove { dst } => {
                    let s = dst.to_string_lossy();
                    if s.ends_with(".pc.tsx") || s.ends_with(".pc.css") {
                        self.tracked_companion_disk_fps.insert(
                            SessionStore::canonical_or_absolute(dst),
                            "__MISSING__".to_string(),
                        );
                    }
                }
            }
        }
    }

    /// Seed initial companion (`.pc.tsx`/`.pc.css`) and bounded non-`.pc` host-file disk
    /// baselines at session open for directory-backed sessions, accurately tracking any unreadable,
    /// skipped, symlinked, depth-exceeded, or oversized paths instead of one coarse boolean (P2.1).
    pub(crate) fn seed_initial_disk_baselines(&mut self) {
        if self.is_archive_session() {
            return;
        }
        fn walk_bounded(
            root: &Path,
            depth: usize,
            max_depth: usize,
            budget: &mut usize,
            budget_exhausted: &mut bool,
            unscanned_dirs: &mut std::collections::BTreeSet<PathBuf>,
            unscanned_files: &mut std::collections::BTreeSet<PathBuf>,
            out: &mut Vec<PathBuf>,
        ) {
            if depth > max_depth {
                unscanned_dirs.insert(SessionStore::canonical_or_absolute(root));
                return;
            }
            if *budget == 0 {
                *budget_exhausted = true;
                unscanned_dirs.insert(SessionStore::canonical_or_absolute(root));
                return;
            }
            let Ok(rd) = std::fs::read_dir(root) else {
                unscanned_dirs.insert(SessionStore::canonical_or_absolute(root));
                return;
            };
            for entry_res in rd {
                let Ok(entry) = entry_res else {
                    unscanned_dirs.insert(SessionStore::canonical_or_absolute(root));
                    continue;
                };
                if *budget == 0 {
                    *budget_exhausted = true;
                    unscanned_dirs.insert(SessionStore::canonical_or_absolute(root));
                    break;
                }
                let p = entry.path();
                let name = entry.file_name();
                let name_str = name.to_string_lossy();
                if matches!(
                    name_str.as_ref(),
                    ".git" | "node_modules" | "target" | "dist" | ".next" | ".dotwork" | "build" | ".turbo"
                ) {
                    unscanned_dirs.insert(SessionStore::canonical_or_absolute(&p));
                    continue;
                }
                let Ok(ft) = entry.file_type() else {
                    unscanned_files.insert(SessionStore::canonical_or_absolute(&p));
                    unscanned_dirs.insert(SessionStore::canonical_or_absolute(&p));
                    continue;
                };
                if ft.is_symlink() {
                    let canon = SessionStore::canonical_or_absolute(&p);
                    unscanned_files.insert(canon.clone());
                    unscanned_dirs.insert(canon);
                    continue;
                }
                if ft.is_dir() {
                    walk_bounded(
                        &p,
                        depth + 1,
                        max_depth,
                        budget,
                        budget_exhausted,
                        unscanned_dirs,
                        unscanned_files,
                        out,
                    );
                } else if ft.is_file() {
                    *budget = budget.saturating_sub(1);
                    out.push(p);
                }
            }
        }
        if let Some(pc_base) = self.pc_disk_base_dir() {
            if pc_base.is_dir() {
                let mut budget = 1000usize;
                let mut comp_trunc = false;
                let mut comp_unscanned_dirs = std::collections::BTreeSet::new();
                let mut comp_unscanned_files = std::collections::BTreeSet::new();
                let mut files = Vec::new();
                walk_bounded(
                    &pc_base,
                    0,
                    6,
                    &mut budget,
                    &mut comp_trunc,
                    &mut comp_unscanned_dirs,
                    &mut comp_unscanned_files,
                    &mut files,
                );
                for p in files {
                    let s = p.to_string_lossy();
                    if s.ends_with(".pc.tsx") || s.ends_with(".pc.css") {
                        if let Ok(meta) = std::fs::metadata(&p) {
                            if meta.len() <= 4 * 1024 * 1024 {
                                if let Ok(bytes) = std::fs::read(&p) {
                                    self.tracked_companion_disk_fps.insert(
                                        SessionStore::canonical_or_absolute(&p),
                                        sha256_hex(&bytes),
                                    );
                                }
                            }
                        }
                    }
                }
            }
        }
        let mut scan_roots: Vec<PathBuf> = Vec::new();
        if let Some(ref cr) = self.code_root_dir {
            if cr.is_dir() {
                scan_roots.push(cr.clone());
            }
        }
        if let Some(ref er) = self.engines_root_dir {
            if er.is_dir() {
                scan_roots.push(er.clone());
            }
        }
        if let Some(pr) = self.project_root.as_ref().or(self.source_path.as_ref()) {
            if pr.is_dir() && !scan_roots.contains(pr) {
                scan_roots.push(pr.clone());
            }
        }
        let mut budget = 2000usize;
        let mut budget_exhausted = false;
        let mut unscanned_dirs = std::collections::BTreeSet::new();
        let mut unscanned_files = std::collections::BTreeSet::new();
        for root in scan_roots {
            let mut files = Vec::new();
            walk_bounded(
                &root,
                0,
                5,
                &mut budget,
                &mut budget_exhausted,
                &mut unscanned_dirs,
                &mut unscanned_files,
                &mut files,
            );
            for p in files {
                let s = p.to_string_lossy();
                if s.ends_with(".pc") || s.ends_with(".pc.tsx") || s.ends_with(".pc.css") {
                    continue;
                }
                let canon = SessionStore::canonical_or_absolute(&p);
                match std::fs::metadata(&p) {
                    Ok(meta) if meta.len() <= 2 * 1024 * 1024 => match std::fs::read(&p) {
                        Ok(bytes) => {
                            self.initial_host_disk_fps
                                .entry(canon)
                                .or_insert_with(|| sha256_hex(&bytes));
                        }
                        Err(_) => {
                            unscanned_files.insert(canon);
                        }
                    },
                    Ok(_) | Err(_) => {
                        // P2.1: Only mark THIS specific oversized/unreadable file as unscanned
                        // rather than tainting unrelated paths across the whole repo!
                        unscanned_files.insert(canon);
                    }
                }
            }
        }
        self.initial_host_scan_complete = !budget_exhausted;
        self.initial_host_unscanned_dirs = unscanned_dirs;
        self.initial_host_unscanned_files = unscanned_files;
    }

}

/// Deferred session-tracker updates for a two-phase navigation/disk flush (`Audit P1-6`), applied
/// ONLY AFTER both host disk staging AND CAS head persistence succeed!
pub(crate) struct PreparedNavDiskCommit {
    preserve_redo_stack: bool,
    written: Vec<(String, String)>,
    removed: Vec<String>,
    touched_clean: Vec<String>,
    persisted_written: Vec<(String, String)>,
    persisted_removed: Vec<String>,
    persisted_pc: Vec<String>,
    non_pc_writes: Vec<(String, PathBuf, Option<Vec<u8>>)>,
    batch_ops: Vec<DiskBatchOp>,
    removed_companions: Vec<(String, String)>,
    restored_companions: Vec<(String, String)>,
    flushed_project_manifest: Option<(crate::dotproj::DotprojManifest, String)>,
}

impl PreparedNavDiskCommit {
    fn empty(preserve_redo_stack: bool) -> Self {
        Self {
            preserve_redo_stack,
            written: Vec::new(),
            removed: Vec::new(),
            touched_clean: Vec::new(),
            persisted_written: Vec::new(),
            persisted_removed: Vec::new(),
            persisted_pc: Vec::new(),
            non_pc_writes: Vec::new(),
            batch_ops: Vec::new(),
            removed_companions: Vec::new(),
            restored_companions: Vec::new(),
            flushed_project_manifest: None,
        }
    }

    /// Stage updated `last_disk_flushed_non_pc` fingerprints BEFORE CAS `head.json` serialization
    /// so persisted `PersistedDraftMeta` reflects the post-navigation disk state (`C9 P1-02`).
    pub(crate) fn apply_non_pc_flushed_fps_for_cas(&self, s: &mut Session) {
        for (ws_path, _dst, maybe_bytes) in &self.non_pc_writes {
            let fp = match maybe_bytes {
                Some(bytes) => sha256_hex(bytes),
                None => "__MISSING__".to_string(),
            };
            s.last_disk_flushed_non_pc.insert(ws_path.clone(), fp);
        }
    }

    pub(crate) fn commit_session_trackers(self, s: &mut Session) -> Vec<String> {
        if let Some(updated_manifest) = self.flushed_project_manifest {
            s.sync_live_meta_from_manifest_with_mode(&updated_manifest.0, self.preserve_redo_stack);
            s.observed_project_manifest = Some(updated_manifest);
        }
        s.record_persisted_companion_fps(&self.batch_ops);
        for (rel, ext) in self.removed_companions {
            s.removed_pc_companions
                .entry(rel)
                .or_default()
                .insert(ext);
        }
        for (rel, ext) in self.restored_companions {
            if let Some(set) = s.removed_pc_companions.get_mut(&rel) {
                set.remove(&ext);
                if set.is_empty() {
                    s.removed_pc_companions.remove(&rel);
                }
            }
        }
        s.record_persisted_pc_flush(&self.persisted_written, &self.persisted_removed);
        if !s.is_archive_session() {
            for (rel, _) in &self.persisted_written {
                s.watched_disk_pc_rels.insert(rel.clone());
                s.admitted_deep_disk_pc_rels.insert(rel.clone());
            }
            for rel in &self.persisted_removed {
                s.watched_disk_pc_rels.remove(rel);
            }
        }
        for (ws_path, dst, maybe_bytes) in &self.non_pc_writes {
            let fp = match maybe_bytes {
                Some(bytes) => sha256_hex(bytes),
                None => "__MISSING__".to_string(),
            };
            s.last_disk_flushed_non_pc
                .insert(ws_path.clone(), fp.clone());
            s.initial_host_disk_fps
                .insert(SessionStore::canonical_or_absolute(dst), fp.clone());
            if !s.is_archive_session()
                && (ws_path.starts_with("code/") || ws_path.starts_with("engines/"))
            {
                if maybe_bytes.is_some() {
                    s.watched_disk_code_fps.insert(ws_path.clone(), fp);
                    s.admitted_deep_disk_code_paths.insert(ws_path.clone());
                } else {
                    s.watched_disk_code_fps.remove(ws_path);
                }
            }
        }
        let hashes: Vec<(String, String)> = self
            .written
            .iter()
            .map(|(clean, text)| (clean.clone(), sha256_hex(text.as_bytes())))
            .collect();
        channel_ops::record_studio_pc_hashes(s, hashes, &self.removed);
        s.snapshot_pc_files_at_current_rev(&self.touched_clean);
        for clean in &self.persisted_pc {
            if let Some(snap) = s.last_flushed_disk_pc.get_mut(clean) {
                snap.prev_source = None;
                snap.flushed_at_ms = 0;
            }
        }
        self.persisted_pc
    }
}
