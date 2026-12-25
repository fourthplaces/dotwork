use super::*;

/// Hybrid session Paperclip loader: serves live in-memory `.pc` workspace files first and
/// resolves bare external package imports (e.g. `@mothership/kit/buttons`) via
/// [`paperclip::PackageFileLoader`] bounded by the server's configured `allowed_roots`.
pub(super) struct SessionPcLoader {
    memory: paperclip::MemoryFileLoader,
    packages: Option<paperclip::PackageFileLoader>,
    anchor_dir: Option<PathBuf>,
}

impl SessionPcLoader {
    pub(super) fn for_session(
        session: &Session,
        files: &BTreeMap<String, String>,
        allowed_roots: Vec<PathBuf>,
    ) -> Self {
        let mut memory = paperclip::MemoryFileLoader::default();
        for (k, v) in files {
            memory = memory.with_file(k.clone(), v.clone());
        }
        let anchor_dir = session
            .project_root
            .clone()
            .or_else(|| {
                session.source_path.as_ref().map(|p| {
                    if p.is_file() {
                        p.parent().unwrap_or(p).to_path_buf()
                    } else {
                        p.clone()
                    }
                })
            });
        let packages = anchor_dir.as_ref().map(|dir| {
            let loader = paperclip::PackageFileLoader::for_path(dir);
            if allowed_roots.is_empty() {
                loader
            } else {
                loader.with_allowed_roots(allowed_roots)
            }
        });
        Self {
            memory,
            packages,
            anchor_dir,
        }
    }

    fn resolve_anchor_path(&self, from_file: &str) -> String {
        if Path::new(from_file).is_absolute() {
            return from_file.to_string();
        }
        if let Some(ref dir) = self.anchor_dir {
            return dir.join("pc").join(from_file).to_string_lossy().into_owned();
        }
        from_file.to_string()
    }
}

impl paperclip::FileLoader for SessionPcLoader {
    fn load_source(&self, canonical_path: &str) -> Result<String, String> {
        if let Ok(src) = self.memory.load_source(canonical_path) {
            return Ok(src);
        }
        if let Some(ref pkgs) = self.packages {
            return pkgs.load_source(canonical_path);
        }
        self.memory.load_source(canonical_path)
    }

    fn resolve_import(&self, from_file: &str, import_path: &str) -> String {
        if paperclip::is_bare_specifier(import_path) || Path::new(from_file).is_absolute() {
            if let Some(ref pkgs) = self.packages {
                let anchor = self.resolve_anchor_path(from_file);
                return pkgs.resolve_import(&anchor, import_path);
            }
        }
        self.memory.resolve_import(from_file, import_path)
    }

    fn resolve_import_checked(
        &self,
        from_file: &str,
        import_path: &str,
    ) -> Result<String, String> {
        if paperclip::is_bare_specifier(import_path) || Path::new(from_file).is_absolute() {
            if let Some(ref pkgs) = self.packages {
                let anchor = self.resolve_anchor_path(from_file);
                return pkgs.resolve_import_checked(&anchor, import_path);
            }
        }
        Ok(self.memory.resolve_import(from_file, import_path))
    }

    fn module_id(&self, canonical_path: &str) -> String {
        if self.memory.load_source(canonical_path).is_ok() {
            return paperclip::semantic::normalize_path(canonical_path);
        }
        if let Some(ref pkgs) = self.packages {
            return pkgs.module_id(canonical_path);
        }
        paperclip::semantic::normalize_path(canonical_path)
    }

    fn package_meta(&self, canonical_path: &str) -> Option<paperclip::PackageMeta> {
        if self.memory.load_source(canonical_path).is_ok() {
            return None;
        }
        self.packages
            .as_ref()
            .and_then(|p| p.package_meta(canonical_path))
    }

    fn resolve_import_target(
        &self,
        from_file: &str,
        import_path: &str,
    ) -> Option<paperclip::ResolvedImportTarget> {
        if paperclip::is_bare_specifier(import_path) || Path::new(from_file).is_absolute() {
            if let Some(ref pkgs) = self.packages {
                let anchor = self.resolve_anchor_path(from_file);
                return pkgs.resolve_import_target(&anchor, import_path);
            }
        }
        None
    }
}

impl SessionStore {
    /// Write or update a `.pc` source file inside the session's `pc/` directory via the unified
    /// [`SessionReconciler`] + [`WorkspaceDocumentStore`] pipeline (enforcing locks, active leases,
    /// `base_rev` conflict checks, algebraic inverse undo, and matching [`WorkspaceReactor`]s).
    pub fn write_pc_file(
        &self,
        session_id: &str,
        rel_path: &str,
        content: &str,
        author: &str,
    ) -> Result<WritePcOutcome, String> {
        self.write_pc_file_reconciled(
            session_id,
            rel_path,
            content,
            Actor::from_origin(author),
            None,
            ConflictPolicy::LastWriteWins,
        )
    }

    pub fn write_pc_file_reconciled(
        &self,
        session_id: &str,
        rel_path: &str,
        content: &str,
        actor: Actor,
        base_rev: Option<u64>,
        policy: ConflictPolicy,
    ) -> Result<WritePcOutcome, String> {
        let typed_rel = self.parse_session_pc_rel(session_id, rel_path);
        self.write_pc_file_reconciled_typed(session_id, &typed_rel, content, actor, base_rev, policy)
    }

    /// M31 (`P0-04`): Typed internal entry point receiving an already-normalized [`super::PcRelPath`]
    /// so streaming commits and internal writers NEVER double-strip a real nested `pc/` directory!
    pub(crate) fn write_pc_file_reconciled_typed(
        &self,
        session_id: &str,
        rel_path: &super::PcRelPath,
        content: &str,
        actor: Actor,
        base_rev: Option<u64>,
        policy: ConflictPolicy,
    ) -> Result<WritePcOutcome, String> {
        let clean = rel_path.as_str();
        if clean.is_empty() || clean.contains("..") {
            return Err(format!("Invalid .pc path \"{}\".", rel_path.as_str()));
        }
        // Validate syntax up-front before touching the reconciler.
        let new_doc = paperclip::parse_document(content, clean).map_err(|e| e.to_string())?;
        // Compute non-destructive cross-file refactor suggestions from Old AST <-> New AST diff
        // before committing the raw file replace (never silently rewrites other files!).
        // Fast path: parse ONLY the edited file's previous version first; 99%+ of edits (styles,
        // text, layout) have zero symbol-level `diff_documents` changes and skip parsing sibling files!
        let refactor_suggestions = {
            self.try_read_session(session_id)
                .map(|s| {
                    let old_src = s.workspace.read_text(&format!("pc/{clean}"));
                    let Some(old_src) = old_src else {
                        return Vec::new();
                    };
                    let Ok(old_doc) = paperclip::parse_document(&old_src, clean) else {
                        return Vec::new();
                    };
                    if paperclip::diff_documents(&old_doc, &new_doc).is_empty() {
                        return Vec::new();
                    }
                    let pc_files = s.workspace.text_map_under("pc/");
                    let mut docs = BTreeMap::new();
                    let norm_clean = paperclip::semantic::normalize_path(clean);
                    docs.insert(norm_clean.clone(), std::sync::Arc::new(old_doc));
                    for (rel, src) in &pc_files {
                        let norm_rel = paperclip::semantic::normalize_path(rel);
                        if norm_rel == norm_clean {
                            continue;
                        }
                        if let Ok(d) = paperclip::parse_document(src, rel) {
                            docs.insert(norm_rel, std::sync::Arc::new(d));
                        }
                    }
                    let graph_before = paperclip::PcGraph {
                        entry: norm_clean,
                        documents: docs,
                        ..Default::default()
                    };
                    paperclip::suggest_graph_refactors(&graph_before, clean, &new_doc)
                })
                .unwrap_or_default()
        };
        let label = format!("Edited pc/{clean}");
        let outcome = self.reconcile_batch_core_inner(
            session_id,
            actor,
            &label,
            base_rev,
            vec![StateOp::PcReplace {
                path: clean.to_string(),
                content: content.to_string(),
            }],
            policy,
            None,
            None,
            true,
            refactor_suggestions,
            true,
        )?;
        match outcome.status {
            ReconcileStatus::Committed { .. } => {
                let write_out = outcome.write_outcome.ok_or_else(|| {
                    format!("Reconciler did not produce WritePcOutcome for pc/{clean}.")
                })?;
                Ok(write_out)
            }
            ReconcileStatus::Blocked { conflicts } => {
                let first = conflicts
                    .first()
                    .map(|c| format!("{} ({:?})", c.path, c.detail))
                    .unwrap_or_else(|| "conflict".to_string());
                Err(format!("Write blocked by reconciler conflict on {first}."))
            }
            ReconcileStatus::Deferred { holder, lease_id, .. } => Err(format!(
                "Write deferred: path pc/{clean} is currently leased by {holder} ({lease_id})."
            )),
        }
    }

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

    /// Apply a cross-file [`paperclip::GraphMutationOp`] atomically through the unified
    /// [`SessionReconciler`] — updating all affected `.pc` files, Room comment anchors,
    /// and `pc_entries` in a single per-actor undoable transaction!
    pub fn apply_pc_graph_op(
        &self,
        session_id: &str,
        op: paperclip::GraphMutationOp,
        actor: Actor,
        base_rev: Option<u64>,
        policy: ConflictPolicy,
    ) -> Result<Value, String> {
        self.apply_pc_graph_op_with_options(
            session_id,
            op,
            actor,
            base_rev,
            policy,
            false,
            true,
        )
    }

    /// Apply (or dry-run preview) a cross-file [`paperclip::GraphMutationOp`] atomically
    /// through the unified [`SessionReconciler`].
    #[allow(clippy::too_many_arguments)]
    pub fn apply_pc_graph_op_with_options(
        &self,
        session_id: &str,
        op: paperclip::GraphMutationOp,
        actor: Actor,
        base_rev: Option<u64>,
        policy: ConflictPolicy,
        dry_run: bool,
        include_snapshot: bool,
    ) -> Result<Value, String> {
        let (mut graph, current_rev, current_snap) = {
            let guard = self.read_session(session_id)?;
            let s = &*guard;
            let pc_files = s.workspace.text_map_under("pc/");
            let mut docs = BTreeMap::new();
            for (rel, src) in &pc_files {
                // Skip non-Paperclip companion files (e.g. `.ts`/`.js`/`.css` inside `pc/`).
                if !rel.ends_with(".pc") {
                    continue;
                }
                let doc = paperclip::parse_document(src, rel)
                    .map_err(|e| format!("Failed to parse `{rel}`: {e}"))?;
                docs.insert(
                    paperclip::semantic::normalize_path(rel),
                    std::sync::Arc::new(doc),
                );
            }
            let entry = s
                .pc_entries
                .iter()
                .find(|e| e.active)
                .map(|e| paperclip::semantic::normalize_path(&e.path))
                .unwrap_or_else(|| op.primary_file());
            let snap = if dry_run && include_snapshot {
                Some(s.snapshot_json())
            } else {
                None
            };
            (
                paperclip::PcGraph {
                    entry,
                    documents: docs,
                    ..Default::default()
                },
                s.rev,
                snap,
            )
        };

        let graph_outcome =
            paperclip::apply_graph_op(&mut graph, &op).map_err(|e| e.to_string())?;

        if dry_run {
            let mut resp = json!({
                "ok": true,
                "dryRun": true,
                "rev": current_rev,
                "changedFiles": graph_outcome.changed_files,
                "addedFiles": graph_outcome.added_files,
                "removedFiles": graph_outcome.removed_files,
                "impact": graph_outcome.impact,
                "externalApiImpacts": graph_outcome.external_api_impacts,
                "anchorRewrites": graph_outcome.anchor_rewrites,
            });
            if let Some(snap) = current_snap {
                resp["snapshot"] = snap;
            }
            return Ok(resp);
        }

        // Translate the multi-file graph diff into ONE atomic StateOp batch for SessionReconciler
        let mut state_ops: Vec<StateOp> = Vec::new();
        for p in graph_outcome
            .changed_files
            .iter()
            .chain(graph_outcome.added_files.iter())
        {
            if let Some(doc) = graph.documents.get(p) {
                state_ops.push(StateOp::PcReplace {
                    path: p.clone(),
                    content: paperclip::serialize_document(doc),
                });
            }
        }
        for p in &graph_outcome.removed_files {
            state_ops.push(StateOp::PcRemove { path: p.clone() });
        }

        if state_ops.is_empty() {
            let (rev, snap) = {
                let s = self.try_read_session(session_id);
                (
                    s.as_ref().map(|x| x.rev).unwrap_or(0),
                    if include_snapshot {
                        s.map(|x| x.snapshot_json())
                    } else {
                        None
                    },
                )
            };
            let mut resp = json!({
                "ok": true,
                "dryRun": false,
                "rev": rev,
                "changedFiles": [],
                "addedFiles": [],
                "removedFiles": [],
                "impact": graph_outcome.impact,
                "externalApiImpacts": graph_outcome.external_api_impacts,
                "anchorRewrites": graph_outcome.anchor_rewrites,
            });
            if let Some(snap) = snap {
                resp["snapshot"] = snap;
            }
            return Ok(resp);
        }

        let label = format!("Graph refactor ({})", op.primary_file());
        // M34 (`P1-05`): `graph.documents` keys are already canonical PC-relative paths — route
        // directly through `pc_paths_normalized: true` so newly added nested `pc/card.pc` files
        // never re-enter client normalization and collapse onto root `card.pc`!
        let rec = self.reconcile_batch_core_inner(
            session_id,
            actor,
            &label,
            base_rev.or_else(|| (current_rev > 0).then_some(current_rev)),
            state_ops,
            policy,
            None,
            None,
            true,
            Vec::new(),
            true,
        )?;
        match rec.status {
            ReconcileStatus::Committed { .. } => {
                // Rewrite Room comment anchors atomically so pins survive file/component renames
                if !graph_outcome.anchor_rewrites.is_empty() {
                    if let Some(mut s) = self.try_write_session(session_id) {
                        for rw in &graph_outcome.anchor_rewrites {
                            for thread in s.room.threads.values_mut() {
                                if let Some(ThreadAnchor::Html {
                                    file,
                                    component,
                                    orphaned,
                                    ..
                                }) = &mut thread.anchor
                                {
                                    let norm_file = paperclip::semantic::normalize_path(file);
                                    if norm_file == rw.old_file {
                                        let comp_matches = match &rw.old_component {
                                            None => true,
                                            Some(old_c) => component.as_str() == old_c.as_str(),
                                        };
                                        if comp_matches {
                                            *file = rw.new_file.clone();
                                            if let Some(ref new_c) = rw.new_component {
                                                *component = new_c.clone();
                                            }
                                            *orphaned = false;
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                let wo = rec.write_outcome;
                let mut resp = json!({
                    "ok": true,
                    "dryRun": false,
                    "rev": rec.rev,
                    "changedFiles": graph_outcome.changed_files,
                    "addedFiles": graph_outcome.added_files,
                    "removedFiles": graph_outcome.removed_files,
                    "impact": graph_outcome.impact,
                    "externalApiImpacts": graph_outcome.external_api_impacts,
                    "anchorRewrites": graph_outcome.anchor_rewrites,
                    "hotReloaded": wo.as_ref().map(|w| w.hot_reloaded).unwrap_or(false),
                    "diagnostics": wo.as_ref().map(|w| &w.diagnostics),
                    "htmlPatchesByCanvas": wo.as_ref().map(|w| &w.html_patches_by_canvas),
                });
                if include_snapshot {
                    resp["snapshot"] = rec.snapshot;
                }
                Ok(resp)
            }
            ReconcileStatus::Blocked { conflicts } => Err(format!(
                "Graph refactor blocked by reconciler conflicts: {conflicts:?}"
            )),
            ReconcileStatus::Deferred { holder, lease_id, .. } => Err(format!(
                "Graph refactor deferred while \"{holder}\" holds lease \"{lease_id}\"."
            )),
        }
    }


    /// Thin convenience wrapper over [`SessionStore::reconcile_batch`] for single-file `.pc` AST
    /// mutations.
    pub fn mutate_pc_file(
        &self,
        session_id: &str,
        rel_path: &str,
        ops: &[paperclip::MutationOp],
        author: &str,
        label: Option<&str>,
    ) -> Result<(u64, WritePcOutcome), String> {
        let state_ops: Vec<StateOp> = ops
            .iter()
            .cloned()
            .map(|op| StateOp::Pc {
                path: rel_path.to_string(),
                op,
            })
            .collect();
        let tx_label = label
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| format!("Mutated pc/{rel_path}"));
        let outcome = self.reconcile_batch(
            session_id,
            Actor::from_origin(author),
            &tx_label,
            None,
            state_ops,
            ConflictPolicy::RejectOnConflict,
        )?;
        match outcome.status {
            ReconcileStatus::Committed { .. } => Ok((
                outcome.rev,
                outcome.write_outcome.unwrap_or(WritePcOutcome {
                    snapshot: outcome.snapshot,
                    diagnostics: Vec::new(),
                    hot_reloaded: false,
                    html_output: None,
                    html_patches: None,
                    html_patches_by_canvas: BTreeMap::new(),
                    mounted_artifacts_updated: BTreeMap::new(),
                    nodes: None,
                    refactor_suggestions: Vec::new(),
                }),
            )),
            ReconcileStatus::Deferred {
                lease_id, holder, ..
            } => Err(format!(
                "Mutation deferred while \"{holder}\" holds lease \"{lease_id}\"."
            )),
            ReconcileStatus::Blocked { conflicts } => {
                Err(format!("Mutation blocked by conflicts: {conflicts:?}"))
            }
        }
    }

    /// Build the Project Graph Index classifying every `pc/*.pc` file cleanly into:
    /// - `tokenFiles` (pure untargeted tokens shared across EVERY engine)
    /// - `styleLibraries` (engine-scoped reusable styles & triggers)
    /// - `canvases` (engine-scoped renderable canvases with declarative `EngineCapabilities`)
    /// - `embeddableWidgets` (public components mountable inside engines with `supportsChildMounts`)
    /// - `allTokens` (merged map of universal token values across all Token Files)
    pub fn project_pc_index(&self, session_id: &str) -> Result<Value, String> {
        let guard = self.read_session(session_id)?;
        let s = &*guard;

        let pc_files = s.effective_pc_files();
        let engine_files = s.workspace.text_map_under("engines/");
        let reg = session_engine_registry(&engine_files);
        let caps_by_target: BTreeMap<String, paperclip::engine::EngineCapabilities> = reg
            .capabilities_list()
            .into_iter()
            .map(|c| (c.target_id.clone(), c))
            .collect();

        let mut token_files = Vec::new();
        let mut style_libraries = Vec::new();
        let mut canvases = Vec::new();
        let mut embeddable_widgets = Vec::new();
        let mut all_tokens = Map::new();
        let mut importers_by_file: BTreeMap<String, Vec<String>> = BTreeMap::new();
        let mut component_used_by: BTreeMap<String, Vec<Value>> = BTreeMap::new();

        let pc_loader = SessionPcLoader::for_session(s, &pc_files, self.allowed_roots());
        for (path, src) in &pc_files {
            if !path.ends_with(".pc") {
                continue;
            }
            let Ok(doc) = paperclip::parse_document(src, path) else {
                continue;
            };
            let mut ns_to_file: BTreeMap<String, String> = BTreeMap::new();
            for imp in &doc.imports {
                let resolved = paperclip::semantic::normalize_path(
                    &paperclip::FileLoader::resolve_import(&pc_loader, path, &imp.path),
                );
                ns_to_file.insert(imp.namespace.clone(), resolved.clone());
                let list = importers_by_file.entry(resolved).or_default();
                if !list.contains(path) {
                    list.push(path.clone());
                }
            }
            fn walk_used_components(
                owner_file: &str,
                owner_comp: &str,
                el: &paperclip::ElementNode,
                ns_to_file: &BTreeMap<String, String>,
                out: &mut BTreeMap<String, Vec<Value>>,
            ) {
                let target_file = match el.namespace.as_deref() {
                    Some(ns) => ns_to_file.get(ns).cloned(),
                    None => Some(owner_file.to_string()),
                };
                if let Some(tf) = target_file {
                    if el.tag.chars().next().is_some_and(|c| c.is_ascii_uppercase()) {
                        let key = format!("{tf}::{}", el.tag);
                        let list = out.entry(key).or_default();
                        let entry = json!({
                            "file": owner_file,
                            "component": owner_comp,
                            "nodeId": el.id,
                        });
                        if !list.iter().any(|v| {
                            v.get("file").and_then(Value::as_str) == Some(owner_file)
                                && v.get("component").and_then(Value::as_str) == Some(owner_comp)
                        }) {
                            list.push(entry);
                        }
                    }
                }
                for child in &el.children {
                    match child {
                        paperclip::ChildNode::Element(c) => {
                            walk_used_components(owner_file, owner_comp, c, ns_to_file, out);
                        }
                        paperclip::ChildNode::Slot { children, .. }
                        | paperclip::ChildNode::Insert { children, .. } => {
                            for sc in children {
                                if let paperclip::ChildNode::Element(c) = sc {
                                    walk_used_components(owner_file, owner_comp, c, ns_to_file, out);
                                }
                            }
                        }
                        paperclip::ChildNode::Text { .. } => {}
                    }
                }
            }
            for comp in &doc.components {
                if let Some(ref root) = comp.render {
                    walk_used_components(path, &comp.name, root, &ns_to_file, &mut component_used_by);
                }
            }
            for frame in &doc.frames {
                walk_used_components(path, "Frame", frame, &ns_to_file, &mut component_used_by);
            }
            match doc.classify_kind() {
                paperclip::PcFileKind::TokenFile => {
                    let mut file_tokens = Map::new();
                    for tok in &doc.tokens {
                        if tok.is_public {
                            let val = paperclip::expr_to_json_value(&tok.value);
                            file_tokens.insert(tok.name.clone(), val.clone());
                            all_tokens.insert(tok.name.clone(), val);
                        }
                    }
                    collect_ns_tokens("", &doc.namespaces, &mut file_tokens, &mut all_tokens);
                    token_files.push(json!({
                        "path": path,
                        "tokens": file_tokens,
                    }));
                }
                paperclip::PcFileKind::StyleLibrary { target } => {
                    let styles: Vec<String> = doc
                        .styles
                        .iter()
                        .filter(|st| st.is_public)
                        .filter_map(|st| st.name.clone())
                        .collect();
                    let triggers: Vec<String> = doc
                        .triggers
                        .iter()
                        .filter(|tr| tr.is_public)
                        .map(|tr| tr.name.clone())
                        .collect();
                    style_libraries.push(json!({
                        "path": path,
                        "target": target,
                        "styles": styles,
                        "triggers": triggers,
                    }));
                }
                paperclip::PcFileKind::Canvas { target } => {
                    let components: Vec<String> =
                        doc.components.iter().map(|c| c.name.clone()).collect();
                    for comp in &doc.components {
                        if comp.is_public {
                            embeddable_widgets.push(json!({
                                "path": path,
                                "target": target,
                                "component": comp.name,
                            }));
                        }
                    }
                    let label = s
                        .pc_entries
                        .iter()
                        .find(|e| e.path == *path)
                        .map(|e| e.label.clone())
                        .unwrap_or_else(|| path.trim_end_matches(".pc").to_string());
                    let capabilities = caps_by_target.get(&target).cloned();
                    canvases.push(json!({
                        "path": path,
                        "target": target,
                        "label": label,
                        "components": components,
                        "capabilities": capabilities,
                    }));
                }
            }
        }

        Ok(json!({
            "tokenFiles": token_files,
            "styleLibraries": style_libraries,
            "canvases": canvases,
            "embeddableWidgets": embeddable_widgets,
            "allTokens": all_tokens,
            "importersByFile": importers_by_file,
            "componentUsedBy": component_used_by,
        }))
    }

    /// Create a new sibling `.pc` Canvas targeting a specific rendering engine (`html`,
    /// `dotwork/skin`, or `dotwork/brushwork`), automatically ensuring a pure `pc/theme.pc`
    /// Token File exists in the project.
    pub fn create_canvas_pc(
        &self,
        session_id: &str,
        target: &str,
        name: Option<&str>,
        author: &str,
    ) -> Result<(String, WritePcOutcome), String> {
        let (title, sources, existing_files) = {
            let guard = self.read_session(session_id)?;
            let s = &*guard;
            (
                s.title.clone(),
                s.sources.clone(),
                s.workspace.text_map_under("pc/").keys().cloned().collect::<Vec<_>>(),
            )
        };

        // Ensure pure `theme.pc` Token File exists first
        if !existing_files.iter().any(|k| k == "theme.pc") {
            let theme_pc = crate::ingest::build_theme_pc(&title, &sources);
            let _ = self.write_pc_file(session_id, "theme.pc", &theme_pc, author)?;
        }

        let base_stem = name
            .map(|n| {
                n.trim()
                    .trim_end_matches(".pc")
                    .chars()
                    .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '-' })
                    .collect::<String>()
            })
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| match target {
                "html" => "card".to_string(),
                "dotwork/skin" => "skin".to_string(),
                "dotwork/brushwork" => "brushwork".to_string(),
                other => other.replace('/', "-"),
            });

        let mut candidate = format!("{base_stem}.pc");
        let mut idx = 2usize;
        while existing_files.contains(&candidate) {
            candidate = format!("{base_stem}-{idx}.pc");
            idx += 1;
        }

        let comp_name = base_stem
            .split(['-', '_'])
            .filter(|s| !s.is_empty())
            .map(|part| {
                let mut chars = part.chars();
                match chars.next() {
                    Some(c) => format!("{}{}", c.to_ascii_uppercase(), chars.as_str()),
                    None => String::new(),
                }
            })
            .collect::<String>();
        let comp_name = if comp_name.is_empty() {
            "Canvas".to_string()
        } else {
            comp_name
        };

        let content = match target {
            "html" => format!(
                "target html\n\n\
import \"./theme.pc\" as theme\n\n\
public style cardSurface {{\n\
  background: var(theme.surface)\n\
  color: var(theme.ink)\n\
  border: 1px solid var(theme.border)\n\
  border-radius: var(theme.radius)\n\
}}\n\n\
/** @frame(x: 40, y: 40, width: 480, height: 260) */\n\
public component {comp_name} {{\n\
  prop title = \"{}\"\n\
  variant hovered trigger {{ \":hover\", \":focus-visible\" }}\n\
  render article root {{\n\
    style extends cardSurface {{\n\
      padding: 24px\n\
      display: flex\n\
      flex-direction: column\n\
      gap: 12px\n\
    }}\n\
    style variant hovered {{\n\
      border-color: var(theme.hot2)\n\
    }}\n\
    h2 heading {{\n\
      style {{ margin: 0; color: var(theme.ink) }}\n\
      text title\n\
    }}\n\
    slot children\n\
  }}\n\
}}\n",
                title.replace('"', "'")
            ),
            "dotwork/skin" => format!(
                "target dotwork/skin\n\n\
import \"./theme.pc\" as theme\n\n\
public component {comp_name} {{\n\
  namespace ink {{\n\
    prop lines = var(theme.ink) {{ bind: \"ink\", label: \"Lines\", role: ink }}\n\
    prop deep  = var(theme.deep) {{ label: \"Deep\" }}\n\
    prop far   = var(theme.far) {{ label: \"Far\" }}\n\
    prop gap   = var(theme.gap) {{ label: \"Gap\", role: paper }}\n\
  }}\n\
  namespace stream {{\n\
    prop hot1 = var(theme.hot1) {{ label: \"Accent 1\", role: accent }}\n\
    prop hot2 = var(theme.hot2) {{ label: \"Accent 2\" }}\n\
    prop hot3 = var(theme.hot3) {{ label: \"Accent 3\" }}\n\
  }}\n\
  variant calm trigger {{ tap }}\n\
  render Skin(temporal: continuous, mixSpace: oklab) {{\n\
    Pass main(kind: wgsl, entry: \"shaders/main.wgsl\")\n\
  }}\n\
}}\n"
            ),
            "dotwork/brushwork" => format!(
                "target dotwork/brushwork\n\n\
import \"./theme.pc\" as theme\n\n\
public component {comp_name} {{\n\
  render Book(title: \"{}\") {{\n\
    Scene opening(bg: var(theme.gap)) {{\n\
      Entity subject(dots: 6000) {{\n\
        style {{\n\
          color: var(theme.ink)\n\
        }}\n\
        Flow drift(kind: \"wander\", far: 0.03, duration: 9s)\n\
      }}\n\
    }}\n\
  }}\n\
}}\n",
                title.replace('"', "'")
            ),
            other => format!(
                "target {other}\n\n\
import \"./theme.pc\" as theme\n\n\
public component {comp_name} {{\n\
  prop accent = var(theme.ink)\n\
  render Stage root {{\n\
    style {{ color: var(theme.ink) }}\n\
  }}\n\
}}\n"
            ),
        };

        let outcome = self.write_pc_file(session_id, &candidate, &content, author)?;
        Ok((candidate, outcome))
    }

    /// Compile any `.pc` file in the session through [`dotwork_paperclip::dotwork_engine_registry`]
    /// (returning `targetId`, `capabilities`, `nodes`, `payload`, and `diagnostics`).
    /// Notify Studio that a sibling native companion controller (e.g. `PulseController.swift`
    /// or `AppController.kt`) changed on disk so active live surface runners hot-reload cleanly.
    pub fn notify_companion_source_changed(&self, session_id: &str, rel_path: &str) -> bool {
        let allowed_roots = self.allowed_roots();
        let info = {
            let Some(mut s) = self.try_write_session(session_id) else {
                return false;
            };
            // M29 (`P1-10`): Confine companion notifications to sessions within `allowed_roots`.
            if !allowed_roots.is_empty() {
                let Some(base) = s.pc_disk_base_dir() else {
                    return false;
                };
                let canon_base = Self::canonical_or_absolute(&base);
                if !allowed_roots
                    .iter()
                    .any(|r| canon_base.starts_with(&Self::canonical_or_absolute(r)))
                {
                    return false;
                }
            }
            let active_pc = s
                .focus
                .active_pc_path
                .clone()
                .or_else(|| s.effective_pc_files().keys().next().cloned());
            let Some(path) = active_pc else {
                return false;
            };
            s.rev += 1;
            Some((s.rev, path))
        };
        if let Some((rev, path)) = info {
            self.emit(
                session_id,
                "pc_updated",
                rev,
                json!({
                    "path": path,
                    "companionChanged": rel_path,
                }),
            );
            true
        } else {
            false
        }
    }

    /// Resolve a session-relative `.pc` path to its real canonicalized disk location (if backed by disk).
    /// Rejects `..`/absolute/backslash traversal and enforces containment inside the session's
    /// `project_root` / `source_path` and any configured `allowed_roots`.
    pub fn resolve_pc_disk_path(&self, session_id: &str, pc_path: &str) -> Option<PathBuf> {
        let raw = pc_path.trim();
        if raw.is_empty() || raw.contains('\\') || raw.contains('\0') {
            return None;
        }
        // Reject explicit leading absolute paths (e.g. `//etc/passwd` or `/etc/passwd` outside session)
        // while still stripping a single URL route-prefix `/` or `pc/`.
        let trimmed = raw.strip_prefix('/').unwrap_or(raw);
        let clean = trimmed.strip_prefix("pc/").unwrap_or(trimmed);
        if clean.is_empty() {
            return None;
        }
        let rel_path = Path::new(clean);
        if rel_path.is_absolute()
            || !rel_path
                .components()
                .all(|c| matches!(c, std::path::Component::Normal(_) | std::path::Component::CurDir))
        {
            return None;
        }

        let allowed_canon: Vec<PathBuf> = self
            .allowed_roots()
            .iter()
            .filter_map(|r| std::fs::canonicalize(r).ok())
            .collect();
        let within_allowed = |canon: &Path| -> bool {
            allowed_canon.is_empty() || allowed_canon.iter().any(|root| canon.starts_with(root))
        };

        let s = self.try_read_session(session_id)?;

        if let Some(ref root) = s.project_root {
            if let Ok(root_canon) = std::fs::canonicalize(root) {
                for cand_rel in [rel_path, Path::new(trimmed)] {
                    if !cand_rel.is_absolute()
                        && cand_rel.components().all(|c| {
                            matches!(
                                c,
                                std::path::Component::Normal(_) | std::path::Component::CurDir
                            )
                        })
                    {
                        if let Ok(cand_canon) = std::fs::canonicalize(root_canon.join(cand_rel)) {
                            if cand_canon.starts_with(&root_canon)
                                && cand_canon.is_file()
                                && within_allowed(&cand_canon)
                            {
                                return Some(cand_canon);
                            }
                        }
                    }
                }
            }
        }

        if let Some(ref src) = s.source_path {
            if let Ok(src_canon) = std::fs::canonicalize(src) {
                if src_canon.is_file() {
                    // Only return `source_path` when it actually matches the requested `.pc` file,
                    // or a real file inside `source_path.parent()` matching `rel_path`.
                    if let Some(parent_canon) = src_canon.parent() {
                        if let Ok(cand_canon) = std::fs::canonicalize(parent_canon.join(rel_path)) {
                            if cand_canon.starts_with(parent_canon)
                                && cand_canon.is_file()
                                && within_allowed(&cand_canon)
                            {
                                return Some(cand_canon);
                            }
                        }
                    }
                    if src_canon.file_name().and_then(|n| n.to_str()) == Some(clean)
                        && within_allowed(&src_canon)
                    {
                        return Some(src_canon);
                    }
                    return None;
                }
                if src_canon.is_dir() {
                    for cand_rel in [rel_path, Path::new(trimmed)] {
                        if !cand_rel.is_absolute()
                            && cand_rel.components().all(|c| {
                                matches!(
                                    c,
                                    std::path::Component::Normal(_) | std::path::Component::CurDir
                                )
                            })
                        {
                            if let Ok(cand_canon) = std::fs::canonicalize(src_canon.join(cand_rel))
                            {
                                if cand_canon.starts_with(&src_canon)
                                    && cand_canon.is_file()
                                    && within_allowed(&cand_canon)
                                {
                                    return Some(cand_canon);
                                }
                            }
                        }
                    }
                }
            }
        }
        None
    }

    /// For `target html`, also seeds `html_cache` so subsequent edits stream minimal [`HtmlPatch`]es!
    pub fn compile_pc_engine(&self, session_id: &str, pc_path: &str) -> Result<Value, String> {
        let arc = self.compile_pc_engine_arc(session_id, pc_path)?;
        Ok(Arc::try_unwrap(arc).unwrap_or_else(|v| (*v).clone()))
    }

    /// Compile any `.pc` file through the universal target engine registry, returning a shared
    /// `Arc<Value>` so HTTP cache hits serialize directly without deep-cloning the JSON tree.
    pub fn compile_pc_engine_arc(
        &self,
        session_id: &str,
        pc_path: &str,
    ) -> Result<Arc<Value>, String> {
        let clean_owned = self.normalize_session_pc_rel(session_id, pc_path);
        let clean = clean_owned.as_str();
        // Phase 1 (short READ lock): check `(clean, rev)` cache, load cached AST graph via
        // `s.pc_ast_cache.lock()`, and snapshot compile inputs — NEVER acquires `sessions.write()`
        // on cache hits or during AST loading.
        let (
            graph,
            engine_files,
            asset_blob_entries,
            project_root,
            project_fonts,
            global_styles,
            snap_rev,
            has_streaming,
            cached_diags,
        ) = {
            let guard = self.read_session(session_id)?;
            let s = &*guard;
            let has_streaming = !s.streaming_pc_buffers.is_empty();
            let main_tree_sha = s.workspace.history().live_tree_sha256().to_string();
            let cache_key = s.compile_cache_key(
                self.authority_instance_id(),
                clean,
                "main",
                &main_tree_sha,
                None,
                false,
                None,
            );
            if !has_streaming {
                if let Some(cached_val) = s.compile_cache.get(&cache_key) {
                    return Ok(Arc::clone(cached_val));
                }
            }
            let pc_files = s.effective_pc_files();
            let engine_files = s.workspace.text_map_under("engines/");
            if !pc_files.contains_key(clean) {
                return Err(format!("Paperclip file \"{clean}\" not found."));
            }
            let loader = SessionPcLoader::for_session(s, &pc_files, self.allowed_roots());
            let graph = {
                let mut ast_cache = s.pc_ast_cache.lock();
                paperclip::PcGraph::load_cached(clean, &loader, &mut ast_cache)?
            };
            let cached_diags = if !has_streaming {
                s.diagnostics_cache
                    .lock()
                    .get(clean)
                    .filter(|(r, _)| *r == s.rev)
                    .map(|(_, d)| Arc::clone(d))
            } else {
                None
            };
            let live_view = s.workspace.history().live_view();
            let mut asset_blob_entries: Vec<(String, String)> = Vec::new();
            for (ws_path, doc) in live_view.list_prefix("assets/") {
                let rel = ws_path.strip_prefix("assets/").unwrap_or(&ws_path).to_string();
                asset_blob_entries.push((rel, doc.sha256.clone()));
                asset_blob_entries.push((ws_path, doc.sha256.clone()));
            }
            let raw_global_styles = s.project_global_styles.clone();
            (
                graph,
                engine_files,
                asset_blob_entries,
                s.project_root.clone(),
                s.project_fonts.clone(),
                raw_global_styles,
                s.rev,
                has_streaming,
                cached_diags,
            )
        };

        // Phase 2 (UNLOCKED): resolve global stylesheet files, run validation, HTML/engine
        // lowering, and optional portable GPU compilation without blocking concurrent session
        // reads, WS traffic, or LiveViews.
        let global_styles: Vec<String> = global_styles
            .iter()
            .map(|entry| {
                if paperclip::is_external_or_data_url(entry) {
                    entry.clone()
                } else if let Some(ref root) = project_root {
                    let p = root.join(entry);
                    std::fs::read_to_string(&p).unwrap_or_else(|_| entry.clone())
                } else {
                    entry.clone()
                }
            })
            .collect();
        let reg = session_engine_registry(&engine_files);
        let diagnostics_arc = match cached_diags {
            Some(d) => d,
            None => {
                let computed = Arc::new(paperclip::validate_graph(&graph, &reg.schema_registry()));
                if !has_streaming {
                    if let Some(s) = self.try_read_session(session_id) {
                        if s.rev == snap_rev {
                            s.diagnostics_cache
                                .lock()
                                .insert(clean.to_string(), (snap_rev, Arc::clone(&computed)));
                        }
                    }
                }
                computed
            }
        };
        let diagnostics = diagnostics_arc.as_ref();
        let asset_base = match self.http_base() {
            Some(base) => format!("{base}/api/dotwork/sessions/{session_id}/assets"),
            None => format!("/api/dotwork/sessions/{session_id}/assets"),
        };
        let blob_base = match self.http_base() {
            Some(base) => format!("{base}/api/dotwork/sessions/{session_id}/history/blobs"),
            None => format!("/api/dotwork/sessions/{session_id}/history/blobs"),
        };
        let resolver = paperclip::HttpUrlAssetResolver::new(asset_base, project_root)
            .with_blob_hashes(blob_base, asset_blob_entries);
        let compile_ctx = paperclip::engine::EngineCompileContext {
            asset_resolver: Some(&resolver),
            extra_fonts: &project_fonts,
            global_styles: &global_styles,
            schema_registry: None,
        };
        let mut compiled = reg.compile_with_mounts(&graph, &compile_ctx)?;
        let portable_gpu = if compiled.target_id == "dotwork/brushwork" {
            dotwork_compiler::shader::compile_brushwork_portable_gpu().ok()
        } else {
            None
        };
        let html_out_for_cache = compiled
            .typed_payload
            .take_owned::<paperclip_html::HtmlCssOutput>();

        // Phase 3 (short write lock): apply session companion/asset hydration and commit caches.
        let out = {
            let mut guard = self.write_session(session_id)?;
            let s = &mut *guard;
            let pc_files = s.effective_pc_files();
            let live_view = s.workspace.history().live_view();
            super::history::attach_view_companions_and_assets(
                &mut compiled.payload,
                &compiled.target_id,
                &live_view,
            );
            // Hydrate session dot-paintings (`assets/book.json` + `assets/paintings/*.json`),
            // multiplane `backplates`, `layeredManifest`, and calibrated `look` / `changes` defaults
            // into Brushwork payloads, resolving workspace `assets/...` URLs to immutable blob routes!
            {
                let session_assets = crate::brushwork_assets::Hydration::load(&s.workspace);
                let asset_sha_map: BTreeMap<String, String> = live_view
                    .list_prefix("assets/")
                    .into_iter()
                    .map(|(ws_path, doc)| (ws_path, doc.sha256))
                    .collect();
                let resolve_asset_url = |raw_url: &str| -> Option<String> {
                    let trimmed = raw_url.trim();
                    if trimmed.is_empty()
                        || trimmed.starts_with("http://")
                        || trimmed.starts_with("https://")
                        || trimmed.starts_with("data:")
                        || trimmed.starts_with("/api/")
                    {
                        return None;
                    }
                    let ws_path = trimmed.trim_start_matches("./").trim_start_matches('/');
                    let candidate = if ws_path.starts_with("assets/") {
                        ws_path.to_string()
                    } else {
                        format!("assets/{ws_path}")
                    };
                    let sha256 = asset_sha_map.get(&candidate)?;
                    let fname = candidate.rsplit('/').next().unwrap_or("layer.png");
                    Some(format!(
                        "/api/dotwork/sessions/{session_id}/history/blobs/{sha256}?name={fname}"
                    ))
                };
                let hydrate_payload = |payload: &mut Value| {
                    session_assets.apply(payload);
                    if let Some(obj) = payload.as_object_mut() {
                        // Live-only: resolve workspace `assets/...` URLs on native Paperclip Backplate(...) and layeredManifest!
                        if let Some(bps) = obj.get_mut("backplates").and_then(Value::as_array_mut) {
                            for bp in bps.iter_mut() {
                                if let Some(url) = bp
                                    .get("imageUrl")
                                    .and_then(Value::as_str)
                                    .and_then(&resolve_asset_url)
                                {
                                    bp["imageUrl"] = Value::String(url);
                                }
                            }
                        }
                        if let Some(layers) = obj
                            .get_mut("layeredManifest")
                            .and_then(|m| m.get_mut("layers"))
                            .and_then(Value::as_array_mut)
                        {
                            for layer in layers.iter_mut() {
                                if let Some(url) = layer
                                    .get("url")
                                    .and_then(Value::as_str)
                                    .and_then(&resolve_asset_url)
                                {
                                    layer["url"] = Value::String(url);
                                }
                            }
                        }
                    }
                };
                if compiled.target_id == "dotwork/brushwork" {
                    hydrate_payload(&mut compiled.payload);
                }
                for art in compiled.mounted_artifacts.values_mut() {
                    if art.target_id == "dotwork/brushwork" {
                        hydrate_payload(&mut art.payload);
                    }
                }
            }
            if compiled.target_id == "swiftui" && !compiled.mounted_artifacts.is_empty() {
                let mut extra_assets = s.workspace.bytes_map_under("assets/");
                for (rel, bytes) in s.workspace.bytes_map_under("engines/") {
                    extra_assets.insert(format!("engines/{rel}"), bytes);
                }
                crate::workspace_reactors::enrich_swiftui_mounted_artifacts(
                    &graph,
                    &mut compiled.mounted_artifacts,
                    s.project_root.as_deref(),
                    Some(&extra_assets),
                );
            }
            crate::engine_policy::stamp_mount_read_only(
                &mut compiled.mounted_artifacts,
                &pc_files,
                s.project_root.as_deref(),
            );
            let mut out = json!({
                "targetId": compiled.target_id,
                "capabilities": compiled.capabilities,
                "nodes": compiled.nodes,
                "payload": compiled.payload,
                "mountedArtifacts": compiled.mounted_artifacts,
                "diagnostics": diagnostics,
            });
            if let Some(pg) = portable_gpu {
                out["portableGpu"] = pg;
            }
            let out = Arc::new(out);
            if !has_streaming && s.streaming_pc_buffers.is_empty() && s.rev == snap_rev {
                if let Some(html_out) = html_out_for_cache {
                    s.html_cache.insert(clean.to_string(), html_out);
                }
                s.mount_index.record_canvas_compile(clean, &compiled, &graph);
                let main_tree_sha = s.workspace.history().live_tree_sha256().to_string();
                let cache_key = s.compile_cache_key(
                    self.authority_instance_id(),
                    clean,
                    "main",
                    &main_tree_sha,
                    None,
                    false,
                    None,
                );
                s.compile_cache.insert(cache_key, Arc::clone(&out));
            }
            out
        };
        Ok(out)
    }

    /// Render a warm, isolated `Surface::Web` HTML shell for any `.pc` entry in the session.
    /// Zero inline JS — loads the single-source `/api/dotwork/surface-runtime.js` bundle.
    pub fn render_session_surface_html(
        &self,
        session_id: &str,
        pc_path: &str,
        opts: &crate::surface_html::SurfaceRenderOptions<'_>,
    ) -> Result<String, String> {
        let compiled = self.compile_pc_engine(session_id, pc_path)?;
        let target_id = compiled
            .get("targetId")
            .and_then(Value::as_str)
            .unwrap_or("html");
        let mut engine_entries = BTreeMap::new();
        if let Ok(v) = self.list_engine_files(session_id) {
            if let Some(arr) = v.get("customEngines").and_then(Value::as_array) {
                for item in arr {
                    if let (Some(tid), Some(entry)) = (
                        item.get("targetId").and_then(Value::as_str),
                        item.get("entryPath").and_then(Value::as_str),
                    ) {
                        engine_entries.insert(tid.to_string(), entry.to_string());
                    }
                }
            }
        }
        let engine_entry = if target_id != "html" {
            engine_entries.get(target_id).cloned()
        } else {
            None
        };
        let mut enriched_opts = opts.clone();
        enriched_opts.engine_entries = engine_entries;
        Ok(crate::surface_html::render_surface_html(
            session_id,
            pc_path,
            &compiled,
            engine_entry.as_deref(),
            &enriched_opts,
        ))
    }

    pub fn read_pc_file(&self, session_id: &str, rel_path: &str) -> Result<Option<String>, String> {
        let guard = self.read_session(session_id)?;
        let s = &*guard;
        let clean = s.normalize_pc_rel(rel_path);
        Ok(s.workspace.read_text(&format!("pc/{clean}")))
    }

    /// Look up the exact historical `.pc` source matching a `data-pc-lens-base` / `base-hash`
    /// fingerprint in `pc_rev_history` or `last_flushed_disk_pc`, enabling true 3-way HTML-lens
    /// merges when a human edits Studio concurrently with an agent's lens round-trip.
    pub fn find_pc_snapshot_by_lens_hash(
        &self,
        session_id: &str,
        rel_path: &str,
        lens_base_hash: &str,
    ) -> Result<Option<String>, String> {
        let guard = self.read_session(session_id)?;
        let s = &*guard;
        let clean = s.normalize_pc_rel(rel_path);
        // M35 (`P1-06`): Search ONLY within the current file incarnation (stopping at the newest
        // deletion tombstone!) so HTML-lens merges NEVER cross a delete-and-recreate boundary.
        if let Some(src) = s.find_pc_in_current_incarnation(&clean, |_, candidate| {
            paperclip_html::lens::compute_lens_base_hash(candidate) == lens_base_hash
        }) {
            return Ok(Some(src));
        }
        if let Some(pinned) = s.last_flushed_disk_pc.get(&clean) {
            if paperclip_html::lens::compute_lens_base_hash(&pinned.source) == lens_base_hash {
                return Ok(Some(pinned.source.clone()));
            }
        }
        if let Some(cur) = s.workspace.read_text(&format!("pc/{clean}")) {
            if paperclip_html::lens::compute_lens_base_hash(&cur) == lens_base_hash {
                return Ok(Some(cur));
            }
        }
        Ok(None)
    }

    pub fn list_pc_files(
        &self,
        session_id: &str,
    ) -> Result<(Vec<PcEntrypoint>, BTreeMap<String, String>), String> {
        let guard = self.read_session(session_id)?;
        let s = &*guard;
        let raw_files = s.workspace.text_map_under("pc/");
        let pc_only: BTreeMap<String, String> = raw_files
            .into_iter()
            .filter(|(k, _)| k.ends_with(".pc"))
            .collect();
        let mut entries: Vec<PcEntrypoint> = s
            .pc_entries
            .iter()
            .filter(|e| pc_only.contains_key(&e.path))
            .cloned()
            .collect();
        for (rel, src) in &pc_only {
            if !entries.iter().any(|e| e.path == *rel) {
                let target = paperclip::parse_document(src, rel)
                    .map(|d| d.effective_target().to_string())
                    .unwrap_or_else(|_| "any".to_string());
                let stem = Path::new(rel)
                    .file_stem()
                    .and_then(|st| st.to_str())
                    .unwrap_or("main")
                    .to_string();
                entries.push(PcEntrypoint {
                    id: rel.trim_end_matches(".pc").replace('/', "-"),
                    path: rel.clone(),
                    target,
                    label: stem,
                    active: false,
                });
            }
        }
        Ok((entries, pc_only))
    }

    /// Produce a compressed, addressable Paperclip AST outline (with `#source_id` handles and
    /// optional progressive zoom via `focus`) for ultra-fast, low-token LLM AST inspection and
    /// direct `session_mutate` editing without touching raw `.pc` text.
    pub fn pc_outline(
        &self,
        session_id: &str,
        entry_path: Option<&str>,
        opts: &paperclip::OutlineOptions,
    ) -> Result<paperclip::AstOutline, String> {
        let graph = {
            let guard = self.read_session(session_id)?;
            let s = &*guard;
            let files = s.workspace.text_map_under("pc/");
            let entry = resolve_pc_entry_path(&s.pc_entries, &files, entry_path)?;
            let loader = SessionPcLoader::for_session(s, &files, self.allowed_roots());
            let mut ast_cache = s.pc_ast_cache.lock();
            paperclip::PcGraph::load_cached(&entry, &loader, &mut ast_cache)?
        };
        paperclip::outline_graph(&graph, opts)
    }

    /// Infer the complete target-agnostic [`paperclip::GraphInterface`] (components across the
    /// ENTIRE workspace AST filtered by target compatibility, usage-inferred prop types &
    /// constraints, variants, slots, named nodes, drivers, visible tokens, suggested auto-import
    /// paths/aliases, and cross-workspace where-used references) for the active `.pc` entrypoint.
    pub fn pc_interface(
        &self,
        session_id: &str,
        entry_path: Option<&str>,
    ) -> Result<paperclip::GraphInterface, String> {
        let (graph, workspace_docs, mountable_targets) = {
            let guard = self.read_session(session_id)?;
            let s = &*guard;
            let files = s.effective_pc_files();
            let engine_files = s.workspace.text_map_under("engines/");
            let entry = resolve_pc_entry_path(&s.pc_entries, &files, entry_path)?;
            let loader = SessionPcLoader::for_session(s, &files, self.allowed_roots());
            let mut ast_cache = s.pc_ast_cache.lock();
            let mut graph = paperclip::PcGraph::load_cached(&entry, &loader, &mut ast_cache)?;
            let entry_target = graph
                .entry_doc()
                .map(|d| d.effective_target().to_string())
                .unwrap_or_else(|_| "any".to_string());
            let reg = session_engine_registry(&engine_files);
            let all_caps = reg.capabilities_list();
            let entry_caps = all_caps.iter().find(|c| c.target_id == entry_target);
            let mountable_targets: Vec<String> = match entry_caps {
                Some(cap) if cap.supports_child_mounts => {
                    let explicit = cap
                        .composition
                        .as_ref()
                        .map(|c| c.accepts_child_targets.clone())
                        .unwrap_or_default();
                    if explicit.is_empty() {
                        // Engine accepts ANY registered mountable target dynamically!
                        all_caps
                            .iter()
                            .filter(|other| {
                                other.target_id != entry_target
                                    && other.composition.as_ref().is_some_and(|c| c.mountable)
                            })
                            .map(|other| other.target_id.clone())
                            .collect()
                    } else {
                        explicit
                    }
                }
                _ => Vec::new(),
            };
            let mut workspace_docs = BTreeMap::new();
            for (rel_path, src) in &files {
                if !rel_path.ends_with(".pc") {
                    continue;
                }
                if let Ok(doc) = ast_cache.parse_cached(rel_path, src, &loader) {
                    workspace_docs.insert(rel_path.clone(), doc.clone());
                } else if let Ok((doc, _)) = paperclip::parse_document_streaming(src, rel_path) {
                    workspace_docs.insert(rel_path.clone(), doc);
                }
            }
            // Also index direct Paperclip package components (O(direct deps)) so Studio's Component
            // Library lists target-compatible kit components with bare package auto-imports!
            if let Some(ref pkgs) = loader.packages {
                for pkg in pkgs.discover_direct_packages() {
                    for (abs_pc, _) in paperclip::PackageFileLoader::list_package_pc_files(&pkg) {
                        let key = paperclip::semantic::normalize_path(&abs_pc.to_string_lossy());
                        graph.file_packages.insert(key.clone(), pkg.clone());
                        if workspace_docs.contains_key(&key) {
                            continue;
                        }
                        if let Ok(src) = std::fs::read_to_string(&abs_pc) {
                            if let Ok(doc) = ast_cache.parse_cached(&key, &src, &loader) {
                                workspace_docs.insert(key, doc.clone());
                            }
                        }
                    }
                }
            }
            (graph, workspace_docs, mountable_targets)
        };
        let target_refs: Vec<&str> = mountable_targets.iter().map(String::as_str).collect();
        let schemas = dotwork_paperclip::dotwork_schema_registry();
        paperclip::infer_workspace_graph_interface_with_schemas(
            &graph,
            &workspace_docs,
            &target_refs,
            &schemas,
        )
    }

    /// Build the multi-file semantic index (`PcSemanticIndex`) across ALL `.pc` files in the
    /// session workspace (including unimported / unshowcased files and live stream overlays).
    pub fn pc_index(
        &self,
        session_id: &str,
        entry_path: Option<&str>,
    ) -> Result<paperclip::PcSemanticIndex, String> {
        let (entry, parsed_docs) = {
            let guard = self.read_session(session_id)?;
            let s = &*guard;
            let files = s.effective_pc_files();
            let entry = resolve_pc_entry_path(&s.pc_entries, &files, entry_path)
                .unwrap_or_else(|_| files.keys().next().cloned().unwrap_or_default());
            let loader = SessionPcLoader::for_session(s, &files, self.allowed_roots());
            let mut ast_cache = s.pc_ast_cache.lock();
            let mut docs = BTreeMap::new();
            for (path, src) in files {
                if let Ok(doc) = ast_cache.parse_cached(&path, &src, &loader) {
                    docs.insert(path, (doc.clone(), Some(src)));
                } else if let Ok((doc, _)) = paperclip::parse_document_streaming(&src, &path) {
                    docs.insert(path, (doc, Some(src)));
                }
            }
            (entry, docs)
        };
        Ok(paperclip::PcSemanticIndex::build(&entry, &parsed_docs))
    }

    /// Compile an open session's `.pc` entry directly to readable multi-target source code
    /// (`react`, `swiftui`, `compose`, or `tokens[:json|css|scss|ts|swift]`), sharing the live
    /// session AST cache and returning compiler diagnostics alongside emitted files.
    pub fn compile_pc_target(
        &self,
        session_id: &str,
        entry_path: Option<&str>,
        target: &str,
        package: Option<&str>,
    ) -> Result<Value, String> {
        let (entry, graph, rev, engine_files) = {
            let guard = self.read_session(session_id)?;
            let s = &*guard;
            let files = s.effective_pc_files();
            let entry = resolve_pc_entry_path(&s.pc_entries, &files, entry_path)?;
            let loader = SessionPcLoader::for_session(s, &files, self.allowed_roots());
            let mut ast_cache = s.pc_ast_cache.lock();
            let graph = paperclip::PcGraph::load_cached(&entry, &loader, &mut ast_cache)?;
            let engine_files = s.workspace.text_map_under("engines/");
            (entry, graph, s.rev, engine_files)
        };

        let mut schemas = dotwork_paperclip::dotwork_schema_registry();
        for (rel, raw) in &engine_files {
            if rel.ends_with("/schema.json") || rel == "schema.json" {
                let _ = schemas.register_json(raw);
            }
        }
        let diagnostics = paperclip::validate_graph(&graph, &schemas);
        let stem = Path::new(&entry)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("Component");
        let pascal_stem = paperclip::lower::to_pascal_case(stem);
        let normalized_target = target.trim().to_ascii_lowercase();

        let (canonical_target, files, emitted_types, emitted_components) = match normalized_target
            .as_str()
        {
            "react" | "tsx" | "html" => {
                let lowered = paperclip_html::lower_html_css(&graph)?;
                let css_filename = format!("{stem}.pc.css");
                let tsx_filename = format!("{stem}.pc.tsx");
                let dts_filename = format!("{stem}.pc.d.ts");
                let tsx = paperclip_html::emit_react_tsx(&lowered, &format!("./{css_filename}"));
                let dts = paperclip_html::emit_react_dts(&lowered);
                let components: Vec<String> = graph
                    .entry_doc()
                    .map(|d| d.components.iter().map(|c| c.name.clone()).collect())
                    .unwrap_or_default();
                let types: Vec<String> = graph
                    .entry_doc()
                    .map(|d| d.types.iter().map(|t| t.name.clone()).collect())
                    .unwrap_or_default();
                (
                    "react".to_string(),
                    vec![
                        json!({ "filename": tsx_filename, "language": "tsx", "code": tsx }),
                        json!({ "filename": css_filename, "language": "css", "code": lowered.css }),
                        json!({ "filename": dts_filename, "language": "ts", "code": dts }),
                    ],
                    types,
                    components,
                )
            }
            "swiftui" | "swift" => {
                let sw_opts = dotwork_paperclip::paperclip_native::SwiftUiOptions {
                    platform_bindings: dotwork_paperclip::paperclip_native::collect_platform_bindings(
                        &schemas, "swiftui",
                    ),
                    ..Default::default()
                };
                let out = dotwork_paperclip::paperclip_native::compile_swiftui_with_options(
                    &graph, &sw_opts,
                )?;
                (
                    "swiftui".to_string(),
                    vec![json!({
                        "filename": format!("{pascal_stem}.swift"),
                        "language": "swift",
                        "code": out.swift,
                    })],
                    out.emitted_types,
                    out.emitted_components,
                )
            }
            "swiftui-app" | "ios-app" | "xcode" => {
                let sw_opts = dotwork_paperclip::paperclip_native::SwiftUiOptions {
                    platform_bindings: dotwork_paperclip::paperclip_native::collect_platform_bindings(
                        &schemas, "swiftui",
                    ),
                    ..Default::default()
                };
                let app = dotwork_paperclip::paperclip_native::compile_swiftui_app_with_options(
                    &graph, &entry, &sw_opts,
                )?;
                let files: Vec<Value> = app
                    .files
                    .into_iter()
                    .map(|f| {
                        json!({
                            "filename": f.filename,
                            "language": f.language,
                            "code": f.code,
                        })
                    })
                    .collect();
                (
                    "swiftui-app".to_string(),
                    files,
                    app.emitted_types,
                    app.emitted_components,
                )
            }
            "compose" | "kotlin" | "kt" => {
                let opts = dotwork_paperclip::paperclip_native::ComposeOptions {
                    package: package
                        .filter(|p| !p.trim().is_empty())
                        .unwrap_or("paperclip.generated")
                        .to_string(),
                    platform_bindings: dotwork_paperclip::paperclip_native::collect_platform_bindings(
                        &schemas, "compose",
                    ),
                    ..Default::default()
                };
                let out =
                    dotwork_paperclip::paperclip_native::compile_compose_with_options(&graph, &opts)?;
                (
                    "compose".to_string(),
                    vec![json!({
                        "filename": format!("{pascal_stem}.kt"),
                        "language": "kotlin",
                        "code": out.kotlin,
                    })],
                    out.emitted_types,
                    out.emitted_components,
                )
            }
            t if t == "tokens" || t.starts_with("tokens:") => {
                let fmt_str = t.strip_prefix("tokens:").unwrap_or("json");
                let fmt = paperclip::TokenExportFormat::parse(fmt_str).ok_or_else(|| {
                    format!(
                        "Unknown token format `{fmt_str}`. Use json, css, scss, ts, or swift."
                    )
                })?;
                let code = paperclip::export_tokens(&graph, fmt)?;
                let filename = if fmt_str == "swift" {
                    format!("{pascal_stem}Tokens.swift")
                } else {
                    format!("{stem}.tokens.{fmt_str}")
                };
                (
                    format!("tokens:{fmt_str}"),
                    vec![json!({
                        "filename": filename,
                        "language": fmt_str,
                        "code": code,
                    })],
                    Vec::new(),
                    Vec::new(),
                )
            }
            other => {
                return Err(format!(
                    "Unsupported Paperclip compile target \"{other}\". Use react, swiftui, compose, or tokens[:json|css|scss|ts|swift]."
                ));
            }
        };

        Ok(json!({
            "ok": true,
            "sessionId": session_id,
            "revision": rev,
            "entry": entry,
            "target": canonical_target,
            "files": files,
            "emittedTypes": emitted_types,
            "emittedComponents": emitted_components,
            "diagnostics": diagnostics,
        }))
    }

    /// Sub-millisecond multi-signal semantic search (`pc_find`) combining `.pc` AST names,
    /// doc-comments, `@aka(...)` aliases, inferred visual traits, showcase call-site texts,
    /// live host spatial ARIA + `data-pc-source` UI nodes, and recent focus history.
    pub fn pc_find(
        &self,
        session_id: &str,
        query: &str,
        limit: Option<usize>,
        include_tokens: bool,
    ) -> Result<paperclip::SearchResponse, String> {
        let idx = self.pc_index(session_id, None)?;
        let obs = self.observe(session_id).ok();
        let live_ui = obs
            .as_ref()
            .map(|o| o.focus.live_ui.clone())
            .unwrap_or_default();
        let mut recent_targets = Vec::new();
        if let Some(ref o) = obs {
            if let Some(ref e) = o.focus.selected_entity_id {
                recent_targets.push(e.clone());
            }
            if let Some(ref f) = o.focus.focused_entity_id {
                recent_targets.push(f.clone());
            }
            if let Some(ref l) = o.focus.selected_layer_name {
                recent_targets.push(l.clone());
            }
        }
        Ok(idx.search(&paperclip::SearchRequest {
            query: query.to_string(),
            limit: limit.unwrap_or(6),
            include_tokens,
            live_ui,
            recent_targets,
        }))
    }

    /// Surgical L2 component slice reader: returns ONLY the requested component's `.pc` source
    /// lines + referenced token values + showcase artboard usages (~15-20x smaller than full files).
    pub fn pc_read_component(
        &self,
        session_id: &str,
        file: &str,
        component: &str,
    ) -> Result<paperclip::ComponentSlice, String> {
        let norm = self
            .normalize_session_pc_rel(session_id, file)
            .trim_start_matches("./")
            .to_string();
        let (src, doc, idx, token_values) = {
            let mut guard = self.write_session(session_id)?;
            let s = &mut *guard;
            let files = s.effective_pc_files();
            let matched_key = files
                .keys()
                .find(|k| *k == &norm || k.ends_with(&format!("/{norm}")))
                .cloned()
                .ok_or_else(|| format!("Paperclip file \"{file}\" not found in session."))?;
            let src = files.get(&matched_key).cloned().unwrap_or_default();
            let doc = paperclip::parse_document(&src, &matched_key)
                .map_err(|e| format!("Failed to parse \"{matched_key}\": {e:?}"))?;
            let entry = resolve_pc_entry_path(&s.pc_entries, &files, None)
                .unwrap_or_else(|_| matched_key.clone());
            let mut docs = BTreeMap::new();
            for (path, text) in &files {
                if let Ok(d) = paperclip::parse_document(text, path) {
                    docs.insert(path.clone(), (d, Some(text.clone())));
                }
            }
            let idx = paperclip::PcSemanticIndex::build(&entry, &docs);
            let mut token_values = BTreeMap::new();
            for t in &idx.tokens {
                token_values.insert(t.name.clone(), t.value_summary.clone());
            }
            (src, doc, idx, token_values)
        };
        paperclip::extract_component_slice(&norm, &src, &doc, component, &token_values, Some(&idx))
    }

    /// Project the session's active (or specified) `.pc` entrypoint into a Figma/Paperclip
    /// Layers tree (`Component`, `Instance` with virtual `Insert` slot rows, `Slot`, `Scene`, `Element`, `Text`).
    /// Includes any active live-streaming `.pc` overlay buffers so mid-stream edits appear live!
    pub fn pc_layer_tree(
        &self,
        session_id: &str,
        entry_path: Option<&str>,
    ) -> Result<paperclip::PcLayerTree, String> {
        self.pc_layer_tree_for_incarnation(session_id, entry_path, None)
    }

    pub fn pc_layer_tree_for_incarnation(
        &self,
        session_id: &str,
        entry_path: Option<&str>,
        expected_incarnation: Option<u64>,
    ) -> Result<paperclip::PcLayerTree, String> {
        let (entry, rev, graph_opt) = {
            let guard = self.read_session_for_incarnation(session_id, expected_incarnation)?;
            let s = &*guard;
            let rev = s.rev;
            let files = s.effective_pc_files();
            if files.is_empty() {
                return Ok(paperclip::PcLayerTree {
                    revision: rev,
                    ..paperclip::PcLayerTree::default()
                });
            }
            let Ok(entry) = resolve_pc_entry_path(&s.pc_entries, &files, entry_path) else {
                return Ok(paperclip::PcLayerTree {
                    revision: rev,
                    ..paperclip::PcLayerTree::default()
                });
            };
            let loader = SessionPcLoader::for_session(s, &files, self.allowed_roots());
            let mut ast_cache = s.pc_ast_cache.lock();
            let graph = paperclip::PcGraph::load_cached(&entry, &loader, &mut ast_cache).ok();
            (entry, rev, graph)
        };
        match graph_opt {
            Some(graph) => {
                let schemas = dotwork_paperclip::dotwork_schema_registry();
                let mut tree = paperclip::project_layer_tree_with_schemas(&graph, &schemas);
                tree.revision = rev;
                Ok(tree)
            }
            None => Ok(paperclip::PcLayerTree {
                entry,
                target: String::new(),
                revision: rev,
                nodes: Vec::new(),
            }),
        }
    }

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
        let buf_key = super::StreamBufferKey::WholeFile {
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
                        super::StreamBufferKey::Slice { actor_id, stream_id, .. }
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
                    super::StreamBufferKey::Slice { actor_id, stream_id, .. }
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
                            generation: super::next_stream_buffer_generation(),
                        });
                    entry.content.push_str(chunk);
                    entry.updated_at_ms = now;
                    entry.generation = super::next_stream_buffer_generation();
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
                    let new_gen = super::next_stream_buffer_generation();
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
            let matching_keys: Vec<super::StreamBufferKey> = s
                .streaming_pc_buffers
                .keys()
                .filter(|k| k.actor_id() == actor_id && k.stream_id() == sid_key)
                .cloned()
                .collect();
            let now = now_epoch_ms();
            if let Some(exp_gen) = expected_generation {
                let gen_keys: Vec<super::StreamBufferKey> = matching_keys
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
    pub(super) fn render_streaming_overlay_locked(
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


    /// Evaluate a component (by name) or AST node (by `source_id`) under active variant combos
    /// and optional instance arguments, returning computed styles/args with full provenance.
    pub fn pc_eval_node(
        &self,
        session_id: &str,
        entry_path: Option<&str>,
        target: &str,
        active_variants: &[String],
        instance_args: &Map<String, Value>,
    ) -> Result<paperclip::EvaluatedNode, String> {
        let (entries, files) = self.list_pc_files(session_id)?;
        let entry = resolve_pc_entry_path(&entries, &files, entry_path)?;
        let mut loader = paperclip::MemoryFileLoader::default();
        for (k, v) in files {
            loader = loader.with_file(k, v);
        }
        let graph = paperclip::PcGraph::load(&entry, &loader)?;
        let mut args_map = BTreeMap::new();
        for (k, v) in instance_args {
            args_map.insert(k.clone(), json_value_to_pc_expr(v));
        }
        let ctx = paperclip::EvalContext {
            active_variants: active_variants.iter().cloned().collect(),
            instance_args: args_map,
            overrides: Vec::new(),
        };
        if let Ok(comp_eval) = paperclip::evaluate_component(&graph, None, target, &ctx) {
            return Ok(comp_eval);
        }
        paperclip::evaluate_node_by_id(&graph, target, &ctx)
    }

    /// Tier 2 on-demand Designer node inspection (`paperclip::inspect_node_with_options`) keyed by
    /// canonical opaque `virt_id` (or `frame:N` shorthand) and stamped with the session's monotonic `rev`.
    pub fn pc_inspect_node(
        &self,
        session_id: &str,
        entry_path: Option<&str>,
        virt_id: &str,
        active_variants: &[String],
    ) -> Result<paperclip::InspectedNode, String> {
        self.pc_inspect_node_with_env(
            session_id,
            entry_path,
            virt_id,
            active_variants,
            paperclip::EnvironmentContext::default(),
        )
    }

    /// Tier 2 on-demand Designer node inspection with an explicit [`paperclip::EnvironmentContext`]
    /// (appearance, Dynamic Type / font scale, contrast, device class, viewport dimensions).
    pub fn pc_inspect_node_with_env(
        &self,
        session_id: &str,
        entry_path: Option<&str>,
        virt_id: &str,
        active_variants: &[String],
        environment: paperclip::EnvironmentContext,
    ) -> Result<paperclip::InspectedNode, String> {
        let (entry, rev, has_streaming, graph, engine_files, cached_diags) = {
            let guard = self.read_session(session_id)?;
            let s = &*guard;
            let rev = s.rev;
            let has_streaming = !s.streaming_pc_buffers.is_empty();
            let files = s.effective_pc_files();
            let engine_files = s.workspace.text_map_under("engines/");
            let entry = resolve_pc_entry_path(&s.pc_entries, &files, entry_path)?;
            let loader = SessionPcLoader::for_session(s, &files, self.allowed_roots());
            let graph = {
                let mut ast_cache = s.pc_ast_cache.lock();
                paperclip::PcGraph::load_cached(&entry, &loader, &mut ast_cache)?
            };
            let cached_diags = if !has_streaming {
                s.diagnostics_cache
                    .lock()
                    .get(&entry)
                    .filter(|(r, _)| *r == rev)
                    .map(|(_, d)| Arc::clone(d))
            } else {
                None
            };
            (entry, rev, has_streaming, graph, engine_files, cached_diags)
        };
        let reg = session_engine_registry(&engine_files);
        let schemas = reg.schema_registry();
        let style_models = reg.style_model_registry();
        let diags = match cached_diags {
            Some(d) => d,
            None => {
                let computed = Arc::new(paperclip::validate_graph(&graph, &schemas));
                if !has_streaming {
                    if let Some(s) = self.try_read_session(session_id) {
                        if s.rev == rev {
                            s.diagnostics_cache
                                .lock()
                                .insert(entry.clone(), (rev, Arc::clone(&computed)));
                        }
                    }
                }
                computed
            }
        };
        let variant_set: std::collections::BTreeSet<String> =
            active_variants.iter().cloned().collect();
        let opts = paperclip::InspectOptions {
            registry: Some(&schemas),
            style_models: Some(&style_models),
            environment,
            precomputed_diagnostics: Some(diags.as_slice()),
        };
        let mut inspected =
            paperclip::inspect_node_with_options(&graph, virt_id, &variant_set, &opts)?;
        inspected.revision = rev;
        Ok(inspected)
    }

    /// Tier 2 on-demand Designer `public style` / style mixin inspection (`paperclip::inspect_style_mixin`),
    /// returning `(rev, target, workspace_reuse_count, inspected_mixin)` so Studio renders standalone style
    /// assets via a discriminated union without masquerading as a canvas node.
    pub fn pc_inspect_style_mixin(
        &self,
        session_id: &str,
        entry_path: Option<&str>,
        file: &str,
        mixin_name: &str,
        active_variants: &[String],
    ) -> Result<(u64, String, usize, paperclip::InspectedStyleMixin), String> {
        let (rev, graph, all_files) = {
            let guard = self.read_session(session_id)?;
            let s = &*guard;
            let rev = s.rev;
            let files = s.effective_pc_files();
            let target_entry = if files.contains_key(file) {
                file.to_string()
            } else {
                resolve_pc_entry_path(&s.pc_entries, &files, entry_path)?
            };
            let loader = SessionPcLoader::for_session(s, &files, self.allowed_roots());
            let mut ast_cache = s.pc_ast_cache.lock();
            let graph =
                paperclip::PcGraph::load_cached(&target_entry, &loader, &mut ast_cache)?;
            (rev, graph, files)
        };
        let variant_set: std::collections::BTreeSet<String> =
            active_variants.iter().cloned().collect();
        let inspected = paperclip::inspect_style_mixin(&graph, file, mixin_name, &variant_set)
            .ok_or_else(|| format!("Style mixin \"{mixin_name}\" not found in \"{file}\"."))?;
        let target = graph
            .documents
            .get(file)
            .map(|d| d.effective_target().to_string())
            .unwrap_or_else(|| "html".to_string());
        let mut parsed_docs = std::collections::BTreeMap::new();
        for (p, src) in &all_files {
            if let Ok(doc) = paperclip::parse_document(src, p) {
                parsed_docs.insert(p.clone(), (doc, src.clone()));
            }
        }
        let source_map = paperclip::source_map::build_workspace_source_map(&parsed_docs);
        let reuse_count = source_map.style_mixin_reuse_count(file, mixin_name);
        Ok((rev, target, reuse_count, inspected))
    }

    /// Copy-on-Write *Override in this instance*: materializes the defining component's fallback
    /// children for `(instance_id, slot_name)` (substituting props and qualifying/inlining
    /// cross-file tokens, mixins, and components) into an explicit `insert <slot_name> { ... }`
    /// on the instance via an undoable `MutationOp::OverrideSlot`, returning `(rev, outcome, id_remap)`
    /// so Studio selection follows the newly editable node.
    pub fn pc_override_slot_with_fallback(
        &self,
        session_id: &str,
        entry_path: Option<&str>,
        instance_id: &str,
        slot_name: &str,
        author: &str,
    ) -> Result<(u64, WritePcOutcome, BTreeMap<String, String>), String> {
        let (entry, old_tree, fallback_children) = {
            let guard = self.read_session(session_id)?;
            let s = &*guard;
            let files = s.effective_pc_files();
            let entry = resolve_pc_entry_path(&s.pc_entries, &files, entry_path)?;
            let loader = SessionPcLoader::for_session(s, &files, self.allowed_roots());
            let graph = {
                let mut ast_cache = s.pc_ast_cache.lock();
                paperclip::PcGraph::load_cached(&entry, &loader, &mut ast_cache)?
            };
            let old_tree = paperclip::project_layer_tree(&graph);
            let doc = graph.entry_doc()?;

            // Locate the target instance element in the entry document
            let inst_el = find_element_in_doc_by_id(doc, instance_id).ok_or_else(|| {
                format!("Instance \"{instance_id}\" not found in pc/{entry}.")
            })?;
            let (def_file, def_comp) =
                paperclip::expand::resolve_instance_component(&graph, &entry, inst_el)
                    .ok_or_else(|| {
                        format!("Could not resolve component definition for \"{}\".", inst_el.tag)
                    })?;

            let materialized = paperclip::materialize_slot_fallback(
                &graph, &entry, inst_el, &def_file, def_comp, slot_name,
            )?;
            let cloned: Vec<paperclip::ChildNode> = if materialized.is_empty() {
                vec![paperclip::ChildNode::Text {
                    id: String::new(),
                    name: None,
                    value: paperclip::Expr::Str(slot_name.to_string()),
                    styles: Vec::new(),
                    span: paperclip::Span::default(),
                }]
            } else {
                materialized
            };
            (entry, old_tree, cloned)
        };

        let op = paperclip::MutationOp::OverrideSlot {
            instance_id: instance_id.to_string(),
            slot_name: slot_name.to_string(),
            children: fallback_children,
        };
        let (rev, outcome) = self.mutate_pc_file(
            session_id,
            &entry,
            &[op],
            author,
            Some(&format!("Override slot \"{slot_name}\"")),
        )?;
        let new_tree = self.pc_layer_tree(session_id, Some(&entry))?;
        let id_remap = compute_layer_tree_id_remap(&old_tree, &new_tree);
        Ok((rev, outcome, id_remap))
    }

    pub fn list_code_files(&self, session_id: &str) -> Result<BTreeMap<String, String>, String> {
        let guard = self.read_session(session_id)?;
        let s = &*guard;
        Ok(s.workspace.text_map_under("code/"))
    }

    pub fn read_code_file(&self, session_id: &str, rel_path: &str) -> Result<Option<String>, String> {
        let clean = crate::code_bundler::normalize_code_path(rel_path)?;
        let guard = self.read_session(session_id)?;
        let s = &*guard;
        Ok(s.workspace.read_text(&format!("code/{clean}")))
    }

    pub fn write_code_file(
        &self,
        session_id: &str,
        rel_path: &str,
        content: &str,
    ) -> Result<Value, String> {
        self.write_code_file_as_actor(session_id, rel_path, content, "designer")
    }

    /// M28 (`P1-15`): Write a code document attributed to a verified transport `actor_id` so
    /// FieldLock ownership checks and audit history honor the caller's real principal.
    pub fn write_code_file_as_actor(
        &self,
        session_id: &str,
        rel_path: &str,
        content: &str,
        actor_id: &str,
    ) -> Result<Value, String> {
        let clean = crate::code_bundler::normalize_code_path(rel_path)?;
        let clean_actor = if actor_id.trim().is_empty() {
            "designer"
        } else {
            actor_id.trim()
        };
        let mut tx =
            WorkspaceTransaction::new(clean_actor, "user", format!("Edited code/{clean}"));
        tx.actor_id = Some(clean_actor.to_string());
        tx.ops.push(DocOp::PutText {
            path: format!("code/{clean}"),
            content: content.to_string(),
            media_type: None,
            retention: Some(RetentionPolicy::Versioned),
        });
        let (commit, report, _snap) = self.apply_workspace_transaction(session_id, tx)?;
        Ok(json!({
            "path": clean,
            "rev": commit.rev,
            "checkpointId": commit.checkpoint_id,
            "bundleOk": report.bundle_ok,
            "bundler": report.bundler.unwrap_or_else(|| "passthrough".to_string()),
            "diagnostics": report.code_diagnostics,
        }))
    }

    pub fn bundle_code_file(
        &self,
        session_id: &str,
        rel_path: &str,
        target: crate::code_bundler::BundleTarget,
    ) -> Result<crate::code_bundler::BundleOutput, String> {
        let clean = crate::code_bundler::normalize_code_path(rel_path)?;
        let code_files = {
            let guard = self.read_session(session_id)?;
            let s = &*guard;
            s.workspace.text_map_under("code/")
        };
        Ok(crate::code_bundler::bundle_code_entry(&code_files, &clean, target))
    }

    /// Collect and bundle any `script(..., target: "behavior")` referenced by `.pc` files (or
    /// fallback `code/behavior.ts` / `code/behavior.js`) into a portable ES2020 `behavior.js`.
    pub fn bundle_session_behavior_js(&self, session_id: &str) -> Result<Option<String>, String> {
        let (pc_files, code_files) = {
            let guard = self.read_session(session_id)?;
            let s = &*guard;
            (
                s.workspace.text_map_under("pc/"),
                s.workspace.text_map_under("code/"),
            )
        };
        if code_files.is_empty() {
            return Ok(None);
        }

        // 1. Look for explicit `script(..., target: "behavior")` in any `.pc` file
        let mut behavior_entry: Option<String> = None;
        for (path, src) in &pc_files {
            if let Ok(doc) = paperclip::parse_document(src, path) {
                for comp in &doc.components {
                    for sdecl in &comp.scripts {
                        let mut src_val = None;
                        let mut target_val = None;
                        for (k, v) in &sdecl.args {
                            if let Some(text) = v.as_str_like() {
                                if k == "src" {
                                    src_val = Some(text.to_string());
                                } else if k == "target" {
                                    target_val = Some(text.to_string());
                                }
                            }
                        }
                        if target_val.as_deref() == Some("behavior") {
                            if let Some(raw_src) = src_val {
                                let normalized = raw_src
                                    .trim_start_matches("../")
                                    .trim_start_matches("./")
                                    .trim_start_matches("code/");
                                if code_files.contains_key(normalized) {
                                    behavior_entry = Some(normalized.to_string());
                                    break;
                                }
                            }
                        }
                    }
                    if behavior_entry.is_some() {
                        break;
                    }
                }
            }
            if behavior_entry.is_some() {
                break;
            }
        }

        // 2. Fallback to conventional `code/behavior.ts` or `code/behavior.js`
        if behavior_entry.is_none() {
            for candidate in ["behavior.ts", "behavior.js"] {
                if code_files.contains_key(candidate) {
                    behavior_entry = Some(candidate.to_string());
                    break;
                }
            }
        }

        let Some(entry) = behavior_entry else {
            return Ok(None);
        };
        let out = crate::code_bundler::bundle_code_entry(
            &code_files,
            &entry,
            crate::code_bundler::BundleTarget::PortableBehavior,
        );
        if !out.ok {
            let summary = out
                .diagnostics
                .iter()
                .map(|d| d.message.as_str())
                .collect::<Vec<_>>()
                .join("; ");
            return Err(format!("failed to bundle behavior.js from code/{entry}: {summary}"));
        }
        Ok(Some(out.js))
    }

    /// Single-call AI validation endpoint: validates every `.pc` file against the active
    /// `TargetSchemaRegistry`, optionally checks `code/` bundling, and returns structured
    /// diagnostics + schemas so an AI can self-correct in one turn.
    pub fn validate_pc_workspace(
        &self,
        session_id: &str,
        check_code: bool,
    ) -> Result<Value, String> {
        let (pc_files, code_files, engine_files, project_root) = {
            let guard = self.read_session(session_id)?;
            let s = &*guard;
            (
                s.workspace.text_map_under("pc/"),
                s.workspace.text_map_under("code/"),
                s.workspace.text_map_under("engines/"),
                s.project_root.clone(),
            )
        };

        let reg = session_engine_registry(&engine_files);
        let schemas = reg.schema_registry();

        let mut loader = paperclip::MemoryFileLoader::default();
        for (k, v) in &pc_files {
            loader = loader.with_file(k.clone(), v.clone());
        }

        let linters = dotwork_paperclip::dotwork_linter_registry();
        let lint_cfg = project_root
            .as_deref()
            .map(|r| paperclip::DotworkProjectConfig::load(r).paperclip.lint)
            .unwrap_or_default();
        let mut pc_diagnostics = Vec::new();
        let mut all_ok = true;
        for path in pc_files.keys() {
            match paperclip::PcGraph::load(path, &loader) {
                Ok(graph) => {
                    let report =
                        paperclip::validate_graph_with_lint(&graph, &schemas, &linters, &lint_cfg);
                    for d in report.compiler_diagnostics {
                        if matches!(d.severity, paperclip::DiagnosticSeverity::Error) {
                            all_ok = false;
                        }
                        pc_diagnostics.push(json!({
                            "file": d.file,
                            "severity": d.severity,
                            "code": d.code,
                            "message": d.message,
                            "hint": d.hint,
                            "line": d.line,
                            "col": d.col,
                        }));
                    }
                    for f in report.lint.findings {
                        let d = f.diagnostic;
                        if matches!(d.severity, paperclip::DiagnosticSeverity::Error) {
                            all_ok = false;
                        }
                        pc_diagnostics.push(json!({
                            "file": d.file,
                            "severity": d.severity,
                            "code": d.code,
                            "ruleId": f.rule_id,
                            "message": d.message,
                            "hint": d.hint,
                            "related": f.related,
                            "fixContext": f.fix_context,
                            "line": d.line,
                            "col": d.col,
                        }));
                    }
                }
                Err(err) => {
                    all_ok = false;
                    pc_diagnostics.push(json!({
                        "file": path,
                        "severity": "error",
                        "code": "pc.parse",
                        "message": err,
                    }));
                }
            }
        }

        let mut code_diagnostics = Vec::new();
        if check_code {
            for path in code_files.keys() {
                let res = crate::code_bundler::bundle_code_entry(
                    &code_files,
                    path,
                    crate::code_bundler::BundleTarget::WebEsm,
                );
                if !res.ok {
                    all_ok = false;
                }
                for d in res.diagnostics {
                    code_diagnostics.push(d);
                }
            }
        }

        Ok(json!({
            "ok": all_ok,
            "pcFiles": pc_files.keys().cloned().collect::<Vec<_>>(),
            "codeFiles": code_files.keys().cloned().collect::<Vec<_>>(),
            "pcDiagnostics": pc_diagnostics,
            "codeDiagnostics": code_diagnostics,
            "schemas": schemas.list(),
        }))
    }
}

pub(super) fn custom_engines_summary(engine_files: &BTreeMap<String, String>) -> Vec<Value> {
    // Group custom engines by folder (`<name>/schema.json`, `<name>/engine.ts`)
    let mut custom = Vec::new();
    let mut folders: BTreeMap<String, (Option<String>, Option<String>)> = BTreeMap::new();
    for path in engine_files.keys() {
        if let Some((folder, file)) = path.split_once('/') {
            let entry = folders.entry(folder.to_string()).or_insert((None, None));
            if file == "schema.json" {
                entry.0 = Some(path.clone());
            } else if file == "engine.ts" || file == "engine.tsx" || file == "engine.js" {
                entry.1 = Some(path.clone());
            }
        }
    }
    for (folder, (schema_path, entry_path)) in folders {
        let parsed_schema = schema_path
            .as_ref()
            .and_then(|p| engine_files.get(p))
            .and_then(|raw| serde_json::from_str::<Value>(raw).ok());
        let target_id = parsed_schema
            .as_ref()
            .and_then(|v| v.get("id").and_then(Value::as_str).map(str::to_string))
            .unwrap_or_else(|| format!("custom/{folder}"));
        let label = parsed_schema
            .as_ref()
            .and_then(|v| v.get("label").and_then(Value::as_str).map(str::to_string))
            .unwrap_or_else(|| folder.clone());
        custom.push(json!({
            "folder": folder,
            "targetId": target_id,
            "label": label,
            "schemaPath": schema_path,
            "entryPath": entry_path,
        }));
    }
    custom
}

impl SessionStore {
    pub fn list_engine_files(&self, session_id: &str) -> Result<Value, String> {
        let engine_files = {
            let guard = self.read_session(session_id)?;
            let s = &*guard;
            s.workspace.text_map_under("engines/")
        };
        let reg = session_engine_registry(&engine_files);
        let custom = custom_engines_summary(&engine_files);
        Ok(json!({
            "files": engine_files,
            "customEngines": custom,
            "capabilities": reg.capabilities_list(),
        }))
    }

    pub fn read_engine_file(&self, session_id: &str, rel_path: &str) -> Result<Option<String>, String> {
        let clean = normalize_engine_path(rel_path)?;
        let guard = self.read_session(session_id)?;
        let s = &*guard;
        Ok(s.workspace.read_text(&format!("engines/{clean}")))
    }

    pub fn write_engine_file(
        &self,
        session_id: &str,
        rel_path: &str,
        content: &str,
    ) -> Result<Value, String> {
        self.write_engine_file_as_actor(session_id, rel_path, content, "designer")
    }

    /// M28 (`P1-15`): Write an engine document attributed to a verified transport `actor_id` so
    /// FieldLock ownership checks and audit history honor the caller's real principal.
    pub fn write_engine_file_as_actor(
        &self,
        session_id: &str,
        rel_path: &str,
        content: &str,
        actor_id: &str,
    ) -> Result<Value, String> {
        let clean = normalize_engine_path(rel_path)?;
        if clean.ends_with("schema.json") {
            let _: paperclip::TargetSchema = serde_json::from_str(content)
                .map_err(|e| format!("invalid TargetSchema JSON in engines/{clean}: {e}"))?;
        }
        let clean_actor = if actor_id.trim().is_empty() {
            "designer"
        } else {
            actor_id.trim()
        };
        let mut tx =
            WorkspaceTransaction::new(clean_actor, "user", format!("Edited engines/{clean}"));
        tx.actor_id = Some(clean_actor.to_string());
        tx.ops.push(DocOp::PutText {
            path: format!("engines/{clean}"),
            content: content.to_string(),
            media_type: None,
            retention: Some(RetentionPolicy::Versioned),
        });
        let (commit, report, _snap) = self.apply_workspace_transaction(session_id, tx)?;
        Ok(json!({
            "path": clean,
            "rev": commit.rev,
            "checkpointId": commit.checkpoint_id,
            "bundleOk": report.bundle_ok,
            "diagnostics": report.code_diagnostics,
        }))
    }

    pub fn bundle_engine_file(
        &self,
        session_id: &str,
        rel_path: &str,
    ) -> Result<crate::code_bundler::BundleOutput, String> {
        let clean = normalize_engine_path(rel_path)?;
        let engine_files = {
            let guard = self.read_session(session_id)?;
            let s = &*guard;
            s.workspace.text_map_under("engines/")
        };
        let mut out = crate::code_bundler::bundle_code_entry(
            &engine_files,
            &clean,
            crate::code_bundler::BundleTarget::WebEsm,
        );
        if out.ok {
            if let Some(prelude) = compile_portable_gpu_passes_prelude(&engine_files, &clean) {
                out.js = format!("{prelude}\n{}", out.js);
            }
        }
        Ok(out)
    }

}

/// When bundling a `portable-gpu` custom engine (`schema.json` declares `"runtime": "portable-gpu"`),
/// compiles its `passes/*.wgsl` through `dotwork_compiler::shader::portable_gpu` into GLSL ES 300
/// and returns a lightweight JS prelude hydrating `globalThis.__dotworkPortableGpuPasses[targetId]`.
fn compile_portable_gpu_passes_prelude(
    engine_files: &BTreeMap<String, String>,
    entry_rel: &str,
) -> Option<String> {
    let dir_prefix = match entry_rel.rsplit_once('/') {
        Some((dir, _)) if !dir.is_empty() => format!("{dir}/"),
        _ => String::new(),
    };
    let schema_key = format!("{dir_prefix}schema.json");
    let schema_raw = engine_files.get(&schema_key)?;
    let schema_val: Value = serde_json::from_str(schema_raw).ok()?;
    if schema_val.get("runtime").and_then(Value::as_str) != Some("portable-gpu") {
        return None;
    }
    let target_id = schema_val
        .get("id")
        .or_else(|| schema_val.get("target"))
        .and_then(Value::as_str)?
        .trim()
        .to_string();
    if target_id.is_empty() {
        return None;
    }

    let mut instance_fields: Vec<dotwork_compiler::shader::portable_gpu::InstanceFieldSpec> = Vec::new();
    if let Some(arr) = schema_val.get("instanceLayout").and_then(Value::as_array) {
        for item in arr {
            if let Ok(field) = serde_json::from_value(item.clone()) {
                instance_fields.push(field);
            }
        }
    }

    let passes_prefix = format!("{dir_prefix}passes/");
    let mut compiled_map = serde_json::Map::new();
    for (k, wgsl_src) in engine_files {
        let Some(pass_file) = k.strip_prefix(&passes_prefix) else {
            continue;
        };
        if !pass_file.ends_with(".wgsl") {
            continue;
        }
        let stem = pass_file.trim_end_matches(".wgsl");
        let is_present = stem == "present";
        let rel_wgsl = format!("passes/{pass_file}");
        let req = dotwork_compiler::shader::portable_gpu::PortableGpuPassRequest {
            id: stem.to_string(),
            file: rel_wgsl.clone(),
            wgsl_source: wgsl_src.clone(),
            blend: if is_present {
                dotwork_compiler::shader::portable_gpu::PortableBlendMode::None
            } else {
                dotwork_compiler::shader::portable_gpu::PortableBlendMode::PremultipliedAlpha
            },
            load_op: if is_present {
                dotwork_compiler::shader::portable_gpu::PortableLoadOp::Clear
            } else {
                dotwork_compiler::shader::portable_gpu::PortableLoadOp::Load
            },
            is_final_present: is_present,
            feedback_format: None,
            instance_layout: if is_present {
                Vec::new()
            } else {
                instance_fields.clone()
            },
            asset_textures: Vec::new(),
        };
        if let Ok(compiled) = dotwork_compiler::shader::portable_gpu::compile_portable_gpu_pass(&req) {
            let entry_json = json!({
                "glslEs300Vs": compiled.glsl_es300_vs,
                "glslEs300Fs": compiled.glsl_es300_fs,
                "glslVertexUboBlocks": compiled.glsl_vertex_ubo_blocks,
                "glslFragmentUboBlocks": compiled.glsl_fragment_ubo_blocks,
                "glslUsesFirstInstanceUniform": compiled.glsl_uses_first_instance_uniform,
            });
            compiled_map.insert(rel_wgsl, entry_json);
        }
    }

    if compiled_map.is_empty() {
        return None;
    }
    let id_json = serde_json::to_string(&target_id).ok()?;
    let passes_json = serde_json::to_string(&compiled_map).ok()?;
    Some(format!(
        "globalThis.__dotworkPortableGpuPasses = Object.assign(globalThis.__dotworkPortableGpuPasses || {{}}, {{ [{id_json}]: {passes_json} }});"
    ))
}

pub(super) fn resolve_pc_entry_path_from_paths(
    entries: &[PcEntrypoint],
    paths: &[String],
    requested: Option<&str>,
) -> Result<String, String> {
    let has = |p: &str| paths.iter().any(|k| k == p);
    if let Some(req) = requested {
        let trimmed = req.trim().trim_start_matches('/');
        if has(trimmed) {
            return Ok(trimmed.to_string());
        }
        let clean = trimmed.strip_prefix("pc/").unwrap_or(trimmed);
        if has(clean) {
            return Ok(clean.to_string());
        }
        return Err(format!("Paperclip entry `{clean}` not found in session."));
    }
    if let Some(ep) = entries
        .iter()
        .find(|e| e.active && e.target != "any" && has(&e.path))
        .or_else(|| entries.iter().find(|e| e.target != "any" && has(&e.path)))
        .or_else(|| entries.iter().find(|e| has(&e.path)))
    {
        return Ok(ep.path.clone());
    }
    paths
        .first()
        .cloned()
        .ok_or_else(|| "Session has no `.pc` files.".to_string())
}

pub(super) fn resolve_pc_entry_path(
    entries: &[PcEntrypoint],
    files: &BTreeMap<String, String>,
    requested: Option<&str>,
) -> Result<String, String> {
    if let Some(req) = requested {
        let trimmed = req.trim().trim_start_matches('/');
        if files.contains_key(trimmed) {
            return Ok(trimmed.to_string());
        }
        let stripped = trimmed.strip_prefix("pc/").unwrap_or(trimmed);
        if files.contains_key(stripped) {
            return Ok(stripped.to_string());
        }
        return Err(format!("Paperclip entry `{trimmed}` not found in session."));
    }
    if let Some(ep) = entries
        .iter()
        .find(|e| e.active && e.target != "any" && files.contains_key(&e.path))
        .or_else(|| entries.iter().find(|e| e.target != "any" && files.contains_key(&e.path)))
        .or_else(|| entries.iter().find(|e| files.contains_key(&e.path)))
    {
        return Ok(ep.path.clone());
    }
    files
        .keys()
        .next()
        .cloned()
        .ok_or_else(|| "Session has no `.pc` files.".to_string())
}


pub(super) fn find_element_in_doc_by_id<'a>(
    doc: &'a paperclip::Document,
    target_id: &str,
) -> Option<&'a paperclip::ElementNode> {
    fn walk<'a>(el: &'a paperclip::ElementNode, target_id: &str) -> Option<&'a paperclip::ElementNode> {
        if el.id == target_id {
            return Some(el);
        }
        for ch in &el.children {
            match ch {
                paperclip::ChildNode::Element(ce) => {
                    if let Some(hit) = walk(ce, target_id) {
                        return Some(hit);
                    }
                }
                paperclip::ChildNode::Slot { children, .. }
                | paperclip::ChildNode::Insert { children, .. } => {
                    for sub in children {
                        if let paperclip::ChildNode::Element(ce) = sub {
                            if let Some(hit) = walk(ce, target_id) {
                                return Some(hit);
                            }
                        }
                    }
                }
                paperclip::ChildNode::Text { .. } => {}
            }
        }
        None
    }
    for comp in &doc.components {
        if let Some(ref root) = comp.render {
            if let Some(hit) = walk(root, target_id) {
                return Some(hit);
            }
        }
    }
    for frame in &doc.frames {
        if let Some(hit) = walk(frame, target_id) {
            return Some(hit);
        }
    }
    None
}

/// Structurally diff two `PcLayerTree`s before and after an AST mutation (such as `RenameNode`,
/// `OverrideSlot`, or clearing a filled slot) to produce an explicit `old_virt_id -> new_virt_id`
/// remap table so Studio's selection follows edited/materialized/reset nodes deterministically.
pub(super) fn compute_layer_tree_id_remap(
    old_tree: &paperclip::PcLayerTree,
    new_tree: &paperclip::PcLayerTree,
) -> BTreeMap<String, String> {
    fn remap_subtree_to(
        nodes: &[paperclip::PcLayerNode],
        target_virt_id: &str,
        out: &mut BTreeMap<String, String>,
    ) {
        for node in nodes {
            out.insert(node.virt_id.clone(), target_virt_id.to_string());
            remap_subtree_to(&node.children, target_virt_id, out);
        }
    }

    fn diff_lists(
        old_nodes: &[paperclip::PcLayerNode],
        new_nodes: &[paperclip::PcLayerNode],
        out: &mut BTreeMap<String, String>,
    ) {
        if old_nodes.len() == new_nodes.len() {
            for (o, n) in old_nodes.iter().zip(new_nodes.iter()) {
                if o.kind == n.kind {
                    if o.virt_id != n.virt_id {
                        out.insert(o.virt_id.clone(), n.virt_id.clone());
                    }
                    if let (Some(os), Some(ns)) = (o.source_id.as_deref(), n.source_id.as_deref()) {
                        if os != ns && !os.is_empty() && !ns.is_empty() {
                            out.insert(os.to_string(), ns.to_string());
                        }
                    }
                    // When an InstanceSlot transitions from Empty -> Filled, remap the slot
                    // itself to its first materialized child so CoW selection lands on editable content.
                    if o.kind == paperclip::PcLayerKind::Insert
                        && o.slot_state == Some(paperclip::SlotState::Empty)
                        && n.slot_state == Some(paperclip::SlotState::Filled)
                    {
                        if let Some(first) = n.children.first() {
                            out.insert(o.virt_id.clone(), first.virt_id.clone());
                        }
                    }
                    // When an InstanceSlot transitions Filled -> Fallback/Empty (cleared/reset),
                    // remap any removed caller-inserted descendant back to the owning InstanceSlot!
                    if o.kind == paperclip::PcLayerKind::Insert
                        && o.slot_state == Some(paperclip::SlotState::Filled)
                        && matches!(
                            n.slot_state,
                            Some(paperclip::SlotState::Fallback | paperclip::SlotState::Empty)
                        )
                    {
                        remap_subtree_to(&o.children, &n.virt_id, out);
                        continue;
                    }
                    // When an InstanceSlot transitions Fallback -> Filled with differing child counts,
                    // pair by index for overlapping children and remap any extras to the slot/first child.
                    if o.kind == paperclip::PcLayerKind::Insert
                        && o.slot_state == Some(paperclip::SlotState::Fallback)
                        && n.slot_state == Some(paperclip::SlotState::Filled)
                        && o.children.len() != n.children.len()
                    {
                        let paired = o.children.len().min(n.children.len());
                        diff_lists(&o.children[..paired], &n.children[..paired], out);
                        if o.children.len() > paired {
                            let fallback_target = n
                                .children
                                .first()
                                .map(|c| c.virt_id.as_str())
                                .unwrap_or(n.virt_id.as_str());
                            remap_subtree_to(&o.children[paired..], fallback_target, out);
                        }
                        continue;
                    }
                    diff_lists(&o.children, &n.children, out);
                }
            }
        } else {
            // Best-effort matching by unchanged `virt_id` so nested remaps still propagate
            let new_by_id: std::collections::HashMap<&str, &paperclip::PcLayerNode> = new_nodes
                .iter()
                .map(|n| (n.virt_id.as_str(), n))
                .collect();
            for o in old_nodes {
                if let Some(n) = new_by_id.get(o.virt_id.as_str()) {
                    diff_lists(&o.children, &n.children, out);
                }
            }
        }
    }

    let mut remap = BTreeMap::new();
    diff_lists(&old_tree.nodes, &new_tree.nodes, &mut remap);
    remap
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

