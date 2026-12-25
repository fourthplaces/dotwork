//! Watched filesystem target discovery and external `.pc`/code change & deletion ingestion.

use super::*;

impl SessionStore {
    /// Disk `.pc` roots for all open sessions backed by a filesystem path (exploded `.dotproj`,
    /// single `.pc` file, or folder). Used by [`crate::watch`] to poll external `.pc` edits and
    /// route them through [`Self::ingest_external_pc_change`].
    /// List all filesystem-backed sessions and the `.pc` roots/files they own so `watch.rs` can
    /// poll them and route external edits through [`Self::ingest_external_pc_change`].
    /// Performs all filesystem `stat` calls OUTSIDE the `sessions` read lock and avoids cloning
    /// file contents when listing single-file session paths.
    pub fn watched_pc_targets(&self) -> Vec<WatchedPcTarget> {
        let allowed_roots = self.allowed_roots();
        let path_allowed = |p: &Path| {
            if allowed_roots.is_empty() {
                return true;
            }
            let canon = Self::canonical_or_absolute(p);
            allowed_roots
                .iter()
                .any(|r| canon.starts_with(&Self::canonical_or_absolute(r)))
        };
        let snapshots: Vec<(
            String,
            u64,
            PathBuf,
            bool,
            Option<PathBuf>,
            Vec<PathBuf>,
            bool,
            Option<String>,
            Vec<String>,
        )> = self
            .sessions
            .all_entries()
            .into_iter()
            .filter_map(|(session_id, cell)| {
                let s = cell.read();
                if s.is_archive_session() {
                    return None;
                }
                let src_path = s.source_path.as_ref()?.clone();
                let is_single_pc =
                    src_path.extension().and_then(OsStr::to_str) == Some("pc");
                let pc_root_dir = s.pc_root_dir.clone();
                let pc_allowed_dirs = s.pc_allowed_dirs.clone();
                let pc_key_is_project_relative = s.pc_key_is_project_relative;
                let active_rel = s
                    .pc_entries
                    .iter()
                    .find(|e| e.active)
                    .or_else(|| s.pc_entries.first())
                    .map(|e| e.path.clone());
                // M30 (`P1-09`): Union durable single-file watch subscriptions with live workspace
                // `.pc` paths so deleting and later recreating `solo.pc` stays observable!
                let mut pc_set: std::collections::BTreeSet<String> = s
                    .workspace
                    .list_all()
                    .into_iter()
                    .filter_map(|e| e.path.strip_prefix("pc/").map(str::to_string))
                    .collect();
                if is_single_pc {
                    pc_set.extend(s.single_file_watched_pc_rels.iter().cloned());
                }
                let pc_paths: Vec<String> = pc_set.into_iter().collect();
                Some((
                    session_id,
                    s.incarnation,
                    src_path,
                    is_single_pc,
                    pc_root_dir,
                    pc_allowed_dirs,
                    pc_key_is_project_relative,
                    active_rel,
                    pc_paths,
                ))
            })
            .collect();

        let mut out = Vec::new();
        for (
            session_id,
            incarnation,
            src_path,
            is_single_pc,
            pc_root_dir,
            pc_allowed_dirs,
            pc_key_is_project_relative,
            active_rel,
            pc_paths,
        ) in snapshots
        {
            let push_target = |out: &mut Vec<WatchedPcTarget>,
                               session_id: String,
                               incarnation: u64,
                               root_dir: PathBuf,
                               only_rel_paths: Option<Vec<String>>,
                               rel_prefix: Option<String>| {
                // M29 (`P1-10`): Confine ALL watched PC targets to `allowed_roots` matching
                // `watched_code_targets`!
                if !path_allowed(&root_dir) {
                    return;
                }
                let canonical_root_dir = Self::canonical_or_absolute(&root_dir);
                out.push(WatchedPcTarget {
                    session_id,
                    incarnation,
                    root_dir,
                    canonical_root_dir,
                    only_rel_paths,
                    rel_prefix,
                });
            };
            if is_single_pc {
                // M29/M30 (`P1-09`): Keep watching single-file `.pc` sessions across deletion AND
                // subsequent recreation using durable `single_file_watched_pc_rels`!
                let resolved_root = pc_root_dir
                    .or_else(|| {
                        let src_canon = Self::canonical_or_absolute(&src_path);
                        active_rel
                            .as_deref()
                            .and_then(|rel| {
                                let depth = Path::new(rel).components().count();
                                let mut root = src_canon.clone();
                                for _ in 0..depth {
                                    if !root.pop() {
                                        return None;
                                    }
                                }
                                Some(root)
                            })
                            .or_else(|| src_canon.parent().map(Path::to_path_buf))
                    });
                if let Some(root_dir) = resolved_root {
                    push_target(&mut out, session_id, incarnation, root_dir, Some(pc_paths), None);
                }
            } else if !pc_allowed_dirs.is_empty() {
                // M27 (`P1-8`) + M29 (`P1-09`): Watch ONLY configured `paperclip.dirs` even if a
                // watched dir was deleted after open, so disappeared root dirs reconcile cleanly!
                let base = pc_root_dir.clone().unwrap_or_else(|| src_path.clone());
                let canon_base = Self::canonical_or_absolute(&base);
                for dir in pc_allowed_dirs {
                    let rel_prefix = if pc_key_is_project_relative {
                        let cd = Self::canonical_or_absolute(&dir);
                        cd.strip_prefix(&canon_base)
                            .ok()
                            .map(|p| p.to_string_lossy().replace('\\', "/"))
                            .filter(|s| !s.is_empty())
                    } else {
                        None
                    };
                    push_target(&mut out, session_id.clone(), incarnation, dir, None, rel_prefix);
                }
            } else if src_path.join("project.json").is_file() {
                push_target(&mut out, session_id, incarnation, src_path.join("pc"), None, None);
            } else {
                let root_dir = pc_root_dir.unwrap_or_else(|| {
                    let pc_sub = src_path.join("pc");
                    if pc_sub.is_dir() { pc_sub } else { src_path }
                });
                push_target(&mut out, session_id, incarnation, root_dir, None, None);
            }
        }
        out
    }

    /// M29/M30 (`P1-09`, `P1-10`, `P1-11`): Return the session's disk-backed loaded inventory
    /// `(pc_rels, code_rels, engines_rels)` EXCLUSIVELY for files actually loaded from or observed
    /// on disk — never including unpublished memory-only code files created via `write_code_file`!
    pub fn loaded_disk_watch_inventory(
        &self,
        session_id: &str,
    ) -> Option<(Vec<String>, Vec<String>, Vec<String>)> {
        let s = self.try_read_session(session_id)?;
        if s.is_archive_session() {
            return None;
        }
        let pc: Vec<String> = s.watched_disk_pc_rels.iter().cloned().collect();
        let mut code = Vec::new();
        let mut engines = Vec::new();
        for key in s.watched_disk_code_fps.keys() {
            if let Some(rel) = key.strip_prefix("code/") {
                code.push(rel.to_string());
            } else if let Some(rel) = key.strip_prefix("engines/") {
                engines.push(rel.to_string());
            }
        }
        Some((pc, code, engines))
    }

    /// M31 (`P1-07`): Return durable disk-admitted probe paths `(pc_rels, code_rels, engines_rels)`
    /// that survive confirmed deletions so files deeper than `MAX_DEPTH` are immediately rediscovered
    /// if recreated at the same path!
    pub fn durable_disk_probe_paths(
        &self,
        session_id: &str,
    ) -> Option<(Vec<String>, Vec<String>, Vec<String>)> {
        let s = self.try_read_session(session_id)?;
        if s.is_archive_session() {
            return None;
        }
        let pc: Vec<String> = s.admitted_deep_disk_pc_rels.iter().cloned().collect();
        let mut code = Vec::new();
        let mut engines = Vec::new();
        for key in &s.admitted_deep_disk_code_paths {
            if let Some(rel) = key.strip_prefix("code/") {
                code.push(rel.to_string());
            } else if let Some(rel) = key.strip_prefix("engines/") {
                engines.push(rel.to_string());
            }
        }
        Some((pc, code, engines))
    }

    /// List all filesystem-backed `code/` and `engines/` directories owned by active sessions so
    /// `watch.rs` keeps `CodeBundlerReactor` and `CustomEngineReactor` warm on external disk edits.
    ///
    /// M28 (`P0-08`, `P1-05`): Built EXCLUSIVELY from each session's startup-admitted
    /// `code_root_dir` and `engines_root_dir` (confined to `allowed_roots`) — NEVER independently
    /// walking parent directories or assuming `<base>/code`!
    pub fn watched_code_targets(&self) -> Vec<WatchedCodeTarget> {
        let allowed_roots = self.allowed_roots();
        let path_allowed = |p: &Path| {
            if allowed_roots.is_empty() {
                return true;
            }
            let canon = Self::canonical_or_absolute(p);
            allowed_roots
                .iter()
                .any(|r| canon.starts_with(&Self::canonical_or_absolute(r)))
        };
        let snapshots: Vec<(String, u64, Option<PathBuf>, Option<PathBuf>)> = self
            .sessions
            .all_entries()
            .into_iter()
            .filter_map(|(session_id, cell)| {
                let s = cell.read();
                if s.is_archive_session() {
                    return None;
                }
                Some((
                    session_id,
                    s.incarnation,
                    s.code_root_dir.clone(),
                    s.engines_root_dir.clone(),
                ))
            })
            .collect();

        let mut out = Vec::new();
        for (session_id, incarnation, code_root, engines_root) in snapshots {
            if let Some(code_dir) = code_root {
                let present_or_absent = matches!(
                    std::fs::symlink_metadata(&code_dir),
                    Ok(m) if m.is_dir()
                ) || matches!(
                    std::fs::symlink_metadata(&code_dir),
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound
                );
                if present_or_absent && path_allowed(&code_dir) {
                    out.push(WatchedCodeTarget {
                        session_id: session_id.clone(),
                        incarnation,
                        namespace: "code",
                        root_dir: code_dir,
                    });
                }
            }
            if let Some(engines_dir) = engines_root {
                let present_or_absent = matches!(
                    std::fs::symlink_metadata(&engines_dir),
                    Ok(m) if m.is_dir()
                ) || matches!(
                    std::fs::symlink_metadata(&engines_dir),
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound
                );
                if present_or_absent && path_allowed(&engines_dir) {
                    out.push(WatchedCodeTarget {
                        session_id: session_id.clone(),
                        incarnation,
                        namespace: "engines",
                        root_dir: engines_dir,
                    });
                }
            }
        }
        out
    }

    /// Ingest an external disk edit to `code/<rel_path>` or `engines/<rel_path>` with locked
    /// disk revalidation (`P1-11`: `write_session -> PhysicalDestLocks` + `check_no_unresolved_dest_owner_locked`
    /// + fresh disk byte re-read) and SHA-256 echo suppression, firing `CodeBundlerReactor` /
    /// `CustomEngineReactor` to keep bundles warm.
    ///
    /// M28 (`P0-08`, `P1-05`): Requires an admitted session `code_root_dir`/`engines_root_dir`
    /// inside `allowed_roots` (failing closed when absent or out-of-root) and returns a retryable
    /// `Err(...)` when disk bytes changed between watcher read and locked re-read.
    pub fn ingest_external_code_change(
        &self,
        session_id: &str,
        namespace: &str,
        rel_path: &str,
        content: &str,
    ) -> Result<bool, String> {
        let clean = match namespace {
            "code" => crate::code_bundler::normalize_code_path(rel_path)?,
            "engines" => normalize_engine_path(rel_path)?,
            other => return Err(format!("Unsupported code watch namespace \"{other}\".")),
        };
        if namespace == "engines" && clean.ends_with("schema.json") {
            let _: paperclip::TargetSchema = serde_json::from_str(content)
                .map_err(|e| format!("invalid TargetSchema JSON in engines/{clean}: {e}"))?;
        }
        let allowed_roots = self.allowed_roots();
        let full_key = format!("{namespace}/{clean}");
        let incoming_hash = crate::dotproj::sha256_hex(content.as_bytes());
        let committed_events = {
            let mut guard = self.write_session(session_id)?;
            let s = &mut *guard;
            if s.is_archive_session() {
                return Err(format!(
                    "Refusing external `{namespace}` watcher ingest on archive session."
                ));
            }
            let admitted_root = match namespace {
                "code" => s.code_root_dir.as_ref(),
                "engines" => s.engines_root_dir.as_ref(),
                _ => None,
            }
            .ok_or_else(|| {
                format!("Session \"{session_id}\" has no admitted `{namespace}` root directory.")
            })?;
            let canon_root = Self::canonical_or_absolute(admitted_root);
            let abs_path = admitted_root.join(&clean);
            let canon = Self::canonical_or_absolute(&abs_path);
            if !canon.starts_with(&canon_root) {
                return Err(format!(
                    "Path `{namespace}/{clean}` escapes admitted `{namespace}` root."
                ));
            }
            if !allowed_roots.is_empty()
                && !allowed_roots
                    .iter()
                    .any(|r| canon.starts_with(&Self::canonical_or_absolute(r)))
            {
                return Err(format!(
                    "Path `{namespace}/{clean}` is outside allowed workspace roots."
                ));
            }
            let mut set = std::collections::BTreeSet::new();
            set.insert(canon.clone());
            let _held_dest_lock = acquire_physical_dest_locks(&set)?;
            check_no_unresolved_dest_owner_locked(&canon)?;
            match std::fs::read(&canon) {
                Ok(current_bytes) => {
                    if crate::dotproj::sha256_hex(&current_bytes) != incoming_hash {
                        return Err(format!(
                            "Transient disk mismatch for `{full_key}` during watcher admission (retry)."
                        ));
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                    return Err(format!(
                        "Watched file `{full_key}` disappeared before locked re-read (retry)."
                    ));
                }
                Err(e) => {
                    return Err(format!(
                        "Re-read disk {namespace} file {} during watcher admission: {e}",
                        canon.display()
                    ));
                }
            }
            // M30 (`P1-10`): Compare against the independent disk baseline captured at open/last
            // disk observation! If disk bytes STILL match our observed disk baseline (the file did
            // NOT change on disk!), NEVER overwrite unpublished in-memory Studio edits!
            if s.watched_disk_code_fps
                .get(&full_key)
                .map(String::as_str)
                == Some(incoming_hash.as_str())
            {
                return Ok(false);
            }
            if s.workspace
                .read_text(&full_key)
                .is_some_and(|existing| {
                    crate::dotproj::sha256_hex(existing.as_bytes()) == incoming_hash
                })
            {
                s.watched_disk_code_fps
                    .insert(full_key.clone(), incoming_hash.clone());
                s.admitted_deep_disk_code_paths.insert(full_key.clone());
                return Ok(false);
            }
            // M31 (`P1-04`): Enforce BOTH hard FieldLocks AND active channel leases uniformly!
            let target_fp = crate::reconciler::FieldPath::from_workspace_path(&full_key);
            let blockers: Vec<String> = s
                .reconciler
                .blocking_paths_for_actor(Some("p:filesystem"), now_epoch_ms())
                .into_iter()
                .filter(|bp| bp.conflicts_with(&target_fp))
                .map(|bp| bp.display())
                .collect();
            if !blockers.is_empty() {
                return Err(format!(
                    "External edit of `{full_key}` blocked by active lock/lease ({}).",
                    blockers.join(", ")
                ));
            }
            let mut tx = WorkspaceTransaction::new(
                "p:filesystem",
                "user",
                format!("Disk edit: {full_key}"),
            );
            tx.ops.push(DocOp::PutText {
                path: full_key.clone(),
                content: content.to_string(),
                media_type: None,
                retention: Some(RetentionPolicy::Versioned),
            });
            tx.next_meta = Some(s.capture_meta());
            let commit = s.commit_workspace_preserving_provenance(tx)?;
            s.rev = commit.rev;
            // M31 (`P0-02`): Advance and RETAIN the disk baseline on successful ingestion (never
            // remove it!) so subsequent unpublished Studio edits are protected from periodic sweeps
            // AND subsequent deletions are recognized as disk-observed!
            s.watched_disk_code_fps
                .insert(full_key.clone(), incoming_hash.clone());
            s.admitted_deep_disk_code_paths.insert(full_key.clone());
            let report = s.run_reactors(
                &self.reactors,
                &commit.changed_paths,
                WorkspaceChangeReason::Commit,
            );
            (s.rev, report.events, s.snapshot_json())
        };
        let (rev, events, snap) = committed_events;
        for ev in events {
            self.emit(session_id, &ev.event_type, rev, ev.payload);
        }
        self.emit(
            session_id,
            "session_updated",
            rev,
            json!({
                "origin": "tool:fs-watch",
                "command": "code.disk_observe",
                "path": full_key,
                "snapshot": snap,
            }),
        );
        Ok(true)
    }

    /// M28 (`P1-04`): Lock-guarded ingestion of an external deletion/rename-away of a watched `.pc`
    /// file. Confirms `NotFound` under `PhysicalDestLocks` (and rejects if an unresolved disk-tx
    /// owns the path or a foreign FieldLock blocks removal) before deleting `pc/<rel>` from the
    /// workspace so external deletes/renames never leave ghost documents in memory.
    pub fn ingest_external_pc_deletion(
        &self,
        session_id: &str,
        rel_path: &str,
    ) -> Result<bool, String> {
        let allowed_roots = self.allowed_roots();
        let committed = {
            let mut guard = self.write_session(session_id)?;
            let s = &mut *guard;
            if s.is_archive_session() {
                return Ok(false);
            }
            let clean = s.normalize_pc_rel(rel_path);
            let Some(canon_full) = s.validate_pc_disk_admission(&clean, &allowed_roots)? else {
                return Ok(false);
            };
            let full_key = format!("pc/{clean}");
            if s.workspace.read_text(&full_key).is_none() {
                s.watched_disk_pc_rels.remove(&clean);
                return Ok(false);
            }
            let mut set = std::collections::BTreeSet::new();
            set.insert(canon_full.clone());
            let _held_dest_lock = acquire_physical_dest_locks(&set)?;
            check_no_unresolved_dest_owner_locked(&canon_full)?;
            match std::fs::symlink_metadata(&canon_full) {
                Ok(_) => return Ok(false),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => {
                    return Err(format!(
                        "Stat disk .pc file {} during deletion check: {e}",
                        canon_full.display()
                    ));
                }
            }
            // M31 (`P1-04`) + M35 (`P1-05`): Enforce BOTH hard FieldLocks AND active channel leases
            // across the deleted `.pc` file AND any induced `pc_entries` / `activePcEntry` metadata!
            let mut target_fps = vec![crate::reconciler::FieldPath::from_workspace_path(&full_key)];
            let mut next_entries = s.pc_entries.clone();
            next_entries.retain(|e| e.path != clean);
            if !next_entries.is_empty() && !next_entries.iter().any(|e| e.active) {
                next_entries[0].active = true;
            }
            let pre_meta = s.capture_meta();
            let next_meta = s.capture_meta_with(None, Some(&next_entries));
            let induced_meta_paths =
                crate::history_engine::compose::collect_meta_changed_field_paths(
                    &pre_meta,
                    &next_meta,
                );
            for mp in &induced_meta_paths {
                target_fps.push(crate::reconciler::FieldPath::parse(mp));
            }
            let blockers: Vec<String> = s
                .reconciler
                .blocking_paths_for_actor(Some("p:filesystem"), now_epoch_ms())
                .into_iter()
                .filter(|bp| target_fps.iter().any(|tfp| bp.conflicts_with(tfp)))
                .map(|bp| bp.display())
                .collect();
            if !blockers.is_empty() {
                return Err(format!(
                    "External deletion of `{full_key}` blocked by active lock/lease ({}).",
                    blockers.join(", ")
                ));
            }
            s.pc_entries = next_entries;
            let mut tx = WorkspaceTransaction::new(
                "p:filesystem",
                "user",
                format!("Disk delete: {full_key}"),
            );
            tx.actor_id = Some("p:filesystem".to_string());
            tx.ops.push(DocOp::Delete {
                path: full_key.clone(),
            });
            tx.next_meta = Some(next_meta);
            let commit = s.commit_workspace_preserving_provenance(tx)?;
            s.rev = commit.rev;
            s.watched_disk_pc_rels.remove(&clean);
            s.last_flushed_disk_pc.remove(&clean);
            // M35 (`P1-06` + `P0-02`): Record deletion tombstone + concurrency touch atomically!
            s.record_workspace_publication(
                commit.rev,
                "p:filesystem",
                format!("Disk delete: {full_key}"),
                &commit.changed_paths,
                &induced_meta_paths,
            );
            let report = s.run_reactors(
                &self.reactors,
                &commit.changed_paths,
                WorkspaceChangeReason::Commit,
            );
            (s.rev, full_key, report.events, s.snapshot_json())
        };
        let (rev, full_key, events, snap) = committed;
        for ev in events {
            self.emit(session_id, &ev.event_type, rev, ev.payload);
        }
        self.emit(
            session_id,
            "session_updated",
            rev,
            json!({
                "origin": "tool:fs-watch",
                "command": "pc.disk_delete",
                "path": full_key,
                "snapshot": snap,
            }),
        );
        Ok(true)
    }

    /// M28 (`P1-04`): Lock-guarded ingestion of an external deletion/rename-away of a watched
    /// `code/<rel>` or `engines/<rel>` file.
    pub fn ingest_external_code_deletion(
        &self,
        session_id: &str,
        namespace: &str,
        rel_path: &str,
    ) -> Result<bool, String> {
        let clean = match namespace {
            "code" => crate::code_bundler::normalize_code_path(rel_path)?,
            "engines" => normalize_engine_path(rel_path)?,
            other => return Err(format!("Unsupported code watch namespace \"{other}\".")),
        };
        let allowed_roots = self.allowed_roots();
        let full_key = format!("{namespace}/{clean}");
        let committed = {
            let mut guard = self.write_session(session_id)?;
            let s = &mut *guard;
            if s.is_archive_session() {
                return Ok(false);
            }
            if s.workspace.read_text(&full_key).is_none() {
                s.watched_disk_code_fps.remove(&full_key);
                return Ok(false);
            }
            // M30 (`P1-10`): Never treat an unpublished memory-only code file (never observed on
            // disk) as an external disk deletion!
            if !s.watched_disk_code_fps.contains_key(&full_key) {
                return Ok(false);
            }
            let admitted_root = match namespace {
                "code" => s.code_root_dir.as_ref(),
                "engines" => s.engines_root_dir.as_ref(),
                _ => None,
            }
            .ok_or_else(|| {
                format!("Session \"{session_id}\" has no admitted `{namespace}` root directory.")
            })?;
            let canon_root = Self::canonical_or_absolute(admitted_root);
            let abs_path = admitted_root.join(&clean);
            let canon = Self::canonical_or_absolute(&abs_path);
            if !canon.starts_with(&canon_root) {
                return Err(format!(
                    "Path `{full_key}` escapes admitted `{namespace}` root."
                ));
            }
            if !allowed_roots.is_empty()
                && !allowed_roots
                    .iter()
                    .any(|r| canon.starts_with(&Self::canonical_or_absolute(r)))
            {
                return Err(format!(
                    "Path `{full_key}` is outside allowed workspace roots."
                ));
            }
            let mut set = std::collections::BTreeSet::new();
            set.insert(canon.clone());
            let _held_dest_lock = acquire_physical_dest_locks(&set)?;
            check_no_unresolved_dest_owner_locked(&canon)?;
            match std::fs::symlink_metadata(&canon) {
                Ok(_) => return Ok(false),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => {
                    return Err(format!(
                        "Stat disk {namespace} file {} during deletion check: {e}",
                        canon.display()
                    ));
                }
            }
            // M31 (`P1-04`): Enforce BOTH hard FieldLocks AND active channel leases uniformly!
            let target_fp = crate::reconciler::FieldPath::from_workspace_path(&full_key);
            let blockers: Vec<String> = s
                .reconciler
                .blocking_paths_for_actor(Some("p:filesystem"), now_epoch_ms())
                .into_iter()
                .filter(|bp| bp.conflicts_with(&target_fp))
                .map(|bp| bp.display())
                .collect();
            if !blockers.is_empty() {
                return Err(format!(
                    "External deletion of `{full_key}` blocked by active lock/lease ({}).",
                    blockers.join(", ")
                ));
            }
            let mut tx = WorkspaceTransaction::new(
                "p:filesystem",
                "user",
                format!("Disk delete: {full_key}"),
            );
            tx.actor_id = Some("p:filesystem".to_string());
            tx.ops.push(DocOp::Delete {
                path: full_key.clone(),
            });
            tx.next_meta = Some(s.capture_meta());
            let commit = s.commit_workspace_preserving_provenance(tx)?;
            s.rev = commit.rev;
            s.watched_disk_code_fps.remove(&full_key);
            let report = s.run_reactors(
                &self.reactors,
                &commit.changed_paths,
                WorkspaceChangeReason::Commit,
            );
            (s.rev, report.events, s.snapshot_json())
        };
        let (rev, events, snap) = committed;
        for ev in events {
            self.emit(session_id, &ev.event_type, rev, ev.payload);
        }
        self.emit(
            session_id,
            "session_updated",
            rev,
            json!({
                "origin": "tool:fs-watch",
                "command": "code.disk_delete",
                "path": full_key,
                "snapshot": snap,
            }),
        );
        Ok(true)
    }

    /// Return `true` if `abs_path` is a `.pc` file owned by at least one active session target
    /// (without reading disk content or mutating session state).
    pub fn owns_external_pc_path_with_targets(
        abs_path: &Path,
        targets: &[WatchedPcTarget],
    ) -> bool {
        if abs_path.extension().and_then(OsStr::to_str) != Some("pc") {
            return false;
        }
        let abs_canon = Self::canonical_or_absolute(abs_path);
        for target in targets {
            let Ok(rel_os) = abs_canon.strip_prefix(&target.canonical_root_dir) else {
                continue;
            };
            if has_parent_dir_component(rel_os) {
                continue;
            }
            let raw_rel = rel_os.to_string_lossy().replace('\\', "/");
            if raw_rel.is_empty() {
                continue;
            }
            let rel = match target.rel_prefix.as_deref() {
                Some(prefix) if !prefix.is_empty() => format!("{prefix}/{raw_rel}"),
                _ => raw_rel,
            };
            if let Some(ref allowed) = target.only_rel_paths {
                if !allowed.iter().any(|p| p == &rel) {
                    continue;
                }
            }
            return true;
        }
        false
    }

    /// Route an absolute disk `.pc` path through [`Self::ingest_external_pc_change`] using a
    /// pre-fetched slice of [`WatchedPcTarget`]s (avoiding redundant scans inside tight loops).
    pub fn ingest_external_pc_path_with_targets(
        &self,
        abs_path: &Path,
        targets: &[WatchedPcTarget],
    ) -> Result<bool, String> {
        if abs_path.extension().and_then(OsStr::to_str) != Some("pc") {
            return Ok(false);
        }
        let abs_canon = Self::canonical_or_absolute(abs_path);
        let mut matched = false;
        let mut cached_content: Option<String> = None;
        for target in targets {
            let Ok(rel_os) = abs_canon.strip_prefix(&target.canonical_root_dir) else {
                continue;
            };
            if has_parent_dir_component(rel_os) {
                continue;
            }
            let raw_rel = rel_os.to_string_lossy().replace('\\', "/");
            if raw_rel.is_empty() {
                continue;
            }
            let rel = match target.rel_prefix.as_deref() {
                Some(prefix) if !prefix.is_empty() => format!("{prefix}/{raw_rel}"),
                _ => raw_rel,
            };
            if let Some(ref allowed) = target.only_rel_paths {
                if !allowed.iter().any(|p| p == &rel) {
                    continue;
                }
            }
            matched = true;
            if cached_content.is_none() {
                let text = std::fs::read_to_string(abs_path).map_err(|e| {
                    format!(
                        "Failed to read external .pc file {}: {e}",
                        abs_path.display()
                    )
                })?;
                cached_content = Some(text);
            }
            if let Some(ref content) = cached_content {
                self.ingest_external_pc_change(&target.session_id, &rel, content)?;
            }
        }
        Ok(matched)
    }

    /// Route an absolute disk `.pc` path through [`Self::ingest_external_pc_change`] for every
    /// active session that owns it. Returns `Ok(true)` if at least one session matched (so legacy
    /// raw disk reload paths can skip `.pc` files already governed by `SessionStore`), and
    /// propagates read or workspace ingestion errors instead of silently suppressing them (P1.7)!
    pub fn ingest_external_pc_path(&self, abs_path: &Path) -> Result<bool, String> {
        if abs_path.extension().and_then(OsStr::to_str) != Some("pc") {
            return Ok(false);
        }
        let targets = self.watched_pc_targets();
        self.ingest_external_pc_path_with_targets(abs_path, &targets)
    }

    /// Ingest an external disk edit to `pc/<rel_path>` (VS Code save, `git checkout`, etc.)
    /// into the authoritative Studio session with ordered SHA-256 self-echo and stale-disk ABA
    /// suppression:
    /// - When disk matches Studio's current committed source, the pending Studio hash frontier for
    ///   this file is cleared (confirming disk caught up, so any subsequent legitimate external
    ///   revert via `git checkout` or IDE undo IS ingested).
    /// - When disk matches an older hash still in the pending Studio frontier (before disk caught
    ///   up), entries up through that hash are drained and the stale flush is suppressed.
    pub fn ingest_external_pc_change(
        &self,
        session_id: &str,
        rel_path: &str,
        content: &str,
    ) -> Result<Option<WritePcOutcome>, String> {
        let incoming_hash = crate::dotproj::sha256_hex(content.as_bytes());
        let allowed_roots = self.allowed_roots.read().clone().unwrap_or_default();
        // M26 (`P1-1`): Always acquire `write_session` FIRST, then `PhysicalDestLocks` inside the
        // session guard (single deadlock-free lock hierarchy `session -> persist_anchor ->
        // PhysicalDestLocks` across all writers and watchers).
        enum IngestResult {
            Noop,
            Valid {
                write_out: WritePcOutcome,
                disk_out: DiskIngestOutcome,
                epoch_bumped: bool,
                reactor_events: Vec<crate::workspace_reactors::ReactorEvent>,
                durability_warning: Option<String>,
                lock_override_warnings: Vec<String>,
            },
            Invalid {
                clean_path: String,
                write_out: WritePcOutcome,
                rev: u64,
                reactor_events: Vec<crate::workspace_reactors::ReactorEvent>,
            },
        }
        let outcome = {
            let mut guard = self.write_session(session_id)?;
            let s = &mut *guard;
            let clean = s.normalize_pc_rel(rel_path);
            let disk_pc_abs = s.validate_pc_disk_admission(&clean, &allowed_roots)?;
            let clean = clean.as_str();
            let _held_dest_lock = if let Some(ref abs_path) = disk_pc_abs {
                let mut set = std::collections::BTreeSet::new();
                let canon = Self::canonical_or_absolute(abs_path);
                set.insert(canon.clone());
                let lock = acquire_physical_dest_locks(&set)?;
                check_no_unresolved_dest_owner_locked(&canon)?;
                // Re-read current disk bytes under `PhysicalDestLocks`: if a newer internal publish
                // or newer external edit already changed the file on disk, discard this stale
                // observation.
                match std::fs::read(abs_path) {
                    Ok(current_bytes) => {
                        if crate::dotproj::sha256_hex(&current_bytes) != incoming_hash {
                            return Ok(None);
                        }
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                        return Ok(None);
                    }
                    Err(e) => {
                        return Err(format!(
                            "Re-read disk .pc file {} during watcher admission: {e}",
                            abs_path.display()
                        ));
                    }
                }
                Some(lock)
            } else {
                None
            };
            // M27 (`P1-6`): Because live disk bytes were ALREADY verified under `PhysicalDestLocks`,
            // suppress ONLY when live disk matches Studio's current committed source — NEVER
            // suppress a genuine external revert (e.g. `git checkout` / IDE undo) using historical
            // `recent_studio_pc_hashes`!
            let matches_current = s
                .workspace
                .read_text(&format!("pc/{clean}"))
                .is_some_and(|existing| {
                    crate::dotproj::sha256_hex(existing.as_bytes()) == incoming_hash
                });
            if matches_current {
                s.recent_studio_pc_hashes.remove(clean);
            }
            if matches_current {
                IngestResult::Noop
            } else if paperclip::parse_document(content, clean).is_ok() {
                let (
                    disk_out,
                    epoch_bumped,
                    reactor_events,
                    durability_warning,
                    lock_override_warnings,
                ) = self.ingest_disk_pc_change_with_base_in_session(
                    s, clean, content, false, None,
                )?;
                s.watched_disk_pc_rels.insert(clean.to_string());
                s.admitted_deep_disk_pc_rels.insert(clean.to_string());
                let html_output = s.html_cache.get(clean).cloned();
                let write_out = WritePcOutcome {
                    snapshot: s.snapshot_json(),
                    diagnostics: Vec::new(),
                    hot_reloaded: true,
                    html_output,
                    html_patches: None,
                    html_patches_by_canvas: BTreeMap::new(),
                    mounted_artifacts_updated: BTreeMap::new(),
                    nodes: None,
                    refactor_suggestions: disk_out.refactor_suggestions.clone(),
                };
                IngestResult::Valid {
                    write_out,
                    disk_out,
                    epoch_bumped,
                    reactor_events,
                    durability_warning,
                    lock_override_warnings,
                }
            } else {
                // M26 (`P1-12`) + M32 (`P1-07`): Non-strict external observation for syntax-invalid
                // `.pc` disk edits, honoring active foreign hard locks AND channel leases uniformly!
                let full = format!("pc/{clean}");
                let target_fp = crate::reconciler::FieldPath::pc_file(clean);
                let blockers: Vec<String> = s
                    .reconciler
                    .blocking_paths_for_actor(Some("p:filesystem"), now_epoch_ms())
                    .into_iter()
                    .filter(|bp| bp.conflicts_with(&target_fp))
                    .map(|bp| bp.display())
                    .collect();
                if !blockers.is_empty() {
                    return Err(format!(
                        "External invalid-.pc observation of `{full}` blocked by active lock/lease ({}).",
                        blockers.join(", ")
                    ));
                }
                let parse_diag = paperclip::parse_document(content, clean)
                    .err()
                    .map(|e| paperclip::Diagnostic {
                        severity: paperclip::DiagnosticSeverity::Error,
                        altitude: paperclip::DiagnosticAltitude::default(),
                        file: clean.to_string(),
                        line: 1,
                        col: 1,
                        code: "pc.parse".to_string(),
                        message: e.to_string(),
                        hint: None,
                        fix: None,
                    });
                let mut tx = WorkspaceTransaction::new(
                    "p:filesystem",
                    "user",
                    format!("Disk edit (invalid .pc): {clean}"),
                );
                tx.ops = vec![DocOp::PutText {
                    path: full.clone(),
                    content: content.to_string(),
                    media_type: None,
                    retention: Some(RetentionPolicy::Versioned),
                }];
                tx.next_meta = Some(s.capture_meta());
                let commit = s.commit_workspace_preserving_provenance(tx)?;
                s.rev = commit.rev;
                // C6 (`P0-03`): Record the invalid external `.pc` save through the single
                // reconciler + incarnation publication finalizer so delayed stale replacements
                // cannot silently overwrite the user's half-written file!
                s.record_workspace_publication(
                    s.rev,
                    "p:filesystem",
                    format!("Disk edit (invalid .pc): {clean}"),
                    std::slice::from_ref(&full),
                    &[],
                );
                s.recent_studio_pc_hashes.remove(clean);
                s.last_flushed_disk_pc.insert(
                    clean.to_string(),
                    DiskFlushedSnapshot {
                        rev: s.rev,
                        sha256: incoming_hash,
                        source: content.to_string(),
                        flushed_at_ms: 0,
                        prev_source: None,
                    },
                );
                let reactor_report = s.run_reactors(
                    &self.reactors,
                    &[full],
                    WorkspaceChangeReason::Commit,
                );
                let mut diagnostics = reactor_report.pc_diagnostics;
                if diagnostics.is_empty() {
                    if let Some(d) = parse_diag {
                        diagnostics.push(d);
                    }
                }
                let html_output = s.html_cache.get(clean).cloned();
                let write_out = WritePcOutcome {
                    snapshot: s.snapshot_json(),
                    diagnostics,
                    hot_reloaded: false,
                    html_output,
                    html_patches: None,
                    html_patches_by_canvas: BTreeMap::new(),
                    mounted_artifacts_updated: BTreeMap::new(),
                    nodes: None,
                    refactor_suggestions: Vec::new(),
                };
                IngestResult::Invalid {
                    clean_path: clean.to_string(),
                    write_out,
                    rev: s.rev,
                    reactor_events: reactor_report.events,
                }
            }
        };
        match outcome {
            IngestResult::Noop => Ok(None),
            IngestResult::Valid {
                write_out,
                disk_out,
                epoch_bumped,
                reactor_events,
                durability_warning,
                lock_override_warnings,
            } => {
                self.emit_disk_pc_ingest_events(
                    session_id,
                    &disk_out,
                    epoch_bumped,
                    reactor_events,
                    durability_warning,
                    lock_override_warnings,
                );
                Ok(Some(write_out))
            }
            IngestResult::Invalid {
                clean_path,
                write_out,
                rev,
                reactor_events,
            } => {
                for ev in reactor_events {
                    self.emit(session_id, &ev.event_type, rev, ev.payload);
                }
                self.emit(
                    session_id,
                    "session_updated",
                    rev,
                    json!({
                        "origin": "tool:fs-watch",
                        "command": "pc.disk_observe_invalid",
                        "path": clean_path,
                        "diagnostics": write_out.diagnostics,
                        "snapshot": write_out.snapshot,
                    }),
                );
                Ok(Some(write_out))
            }
        }
    }
}
