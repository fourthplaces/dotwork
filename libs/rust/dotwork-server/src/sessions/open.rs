//! Session open, startup classification, and close lifecycle extracted from `sessions/mod.rs`.

use super::*;

impl SessionStore {
    pub fn open_session(&self, input: OpenSessionInput) -> Result<(String, u64, Value), String> {
        let has_inline_bytes = input
            .dotproj_bytes
            .as_ref()
            .is_some_and(|b| !b.is_empty())
            || input
                .dotwork_bytes
                .as_ref()
                .is_some_and(|b| !b.is_empty());

        // P0-2: Retain the canonical/absolute path returned by `check_path_allowed` so relative
        // `source_path` inputs NEVER leak relative destinations into `project_root` or `pending.json`!
        let allowed_source_path = if let Some(ref src_path) = input.source_path {
            Some(self.check_path_allowed(src_path)?)
        } else {
            None
        };

        let id_reservation = match input.session_id.clone() {
            Some(want) => {
                if !valid_session_id(&want) {
                    return Err(format!(
                        "Invalid session id \"{want}\": use 1-64 letters, digits, '-', '_' or '.'."
                    ));
                }
                match self.sessions.reserve_explicit(&want)? {
                    Some(res) => res,
                    None => {
                        if let Ok((rev, snap)) = self.snapshot(&want) {
                            return Ok((want, rev, snap));
                        }
                        // Session closed between check and snapshot — retry reservation once.
                        match self.sessions.reserve_explicit(&want)? {
                            Some(res) => res,
                            None => {
                                let (rev, snap) = self.snapshot(&want)?;
                                return Ok((want, rev, snap));
                            }
                        }
                    }
                }
            }
            None => {
                if !has_inline_bytes {
                    if let Some(ref src_path) = input.source_path {
                        if let Some(existing) = self.find_session_by_source_path(src_path) {
                            return Ok(existing);
                        }
                    }
                }
                let boot_hash = dotwork_workspace_store::sha256_hex(
                    self.authority_instance_id.as_bytes(),
                );
                let boot_prefix = &boot_hash[..8.min(boot_hash.len())];
                self.sessions.reserve_auto(boot_prefix, &self.next_id)
            }
        };
        let id = id_reservation.id().to_string();

        let mut designs = Vec::new();
        let mut title = input.title.clone().unwrap_or_else(|| "Untitled Project".to_string());
        let mut engine = input.engine.clone();
        let mut render_module_id = input.render_module_id.clone();
        let mut active_design_id = String::new();
        let mut assets = BTreeMap::new();
        let mut preview_png = None;
        let mut sources = Vec::new();
        let mut sources_files = BTreeMap::new();
        let mut pc_entries = Vec::new();
        let mut pc_files = BTreeMap::new();
        let mut code_files = BTreeMap::new();
        let mut engine_files = BTreeMap::new();
        let mut conversations = BTreeMap::new();
        let mut room_threads_json: Option<String> = None;
        let mut room_messages_jsonl: Option<String> = None;
        let mut room_doodle_json: Option<String> = None;
        let mut project_fonts: Vec<paperclip::FontConfig> = Vec::new();
        let mut project_global_styles: Vec<String> = Vec::new();
        let mut project_assets_policy: Option<paperclip::AssetPolicy> = None;
        let mut project_targets: Vec<paperclip::TargetEmitConfig> = Vec::new();
        let mut project_root: Option<PathBuf> = None;
        let mut pc_root_dir: Option<PathBuf> = None;
        let mut code_root_dir: Option<PathBuf> = None;
        let mut engines_root_dir: Option<PathBuf> = None;
        let normalized_source_path = allowed_source_path.map(|p| {
            let abs = Self::canonical_or_absolute(&p);
            if abs.is_file()
                && abs.file_name().and_then(OsStr::to_str)
                    == Some(paperclip::DOTWORK_CONFIG_FILENAME)
            {
                abs.parent().map(Path::to_path_buf).unwrap_or(abs)
            } else {
                abs
            }
        });
        let session_source_path = if has_inline_bytes {
            None
        } else {
            normalized_source_path.clone()
        };
        let is_inline_archive = has_inline_bytes;
        let allowed_roots_for_open = self.allowed_roots();

        // Phase 3 (Contract 3.2): ALWAYS acquire and hold `_startup_persist_lock` across crash
        // recovery, initial project/file loading, AND `open_session`-only startup classification
        // whenever a non-archive disk backing has a persist anchor (zero race with concurrent first
        // publishers — Gate A2!).
        let mut startup_persist_lock = if !has_inline_bytes {
            if let Some(ref src_path) = normalized_source_path {
                let is_archive_file = src_path.is_file()
                    && matches!(
                        src_path.extension().and_then(OsStr::to_str),
                        Some("dotproj" | "dotwork")
                    );
                if !is_archive_file {
                    let persist_dir = live_draft::live_draft_persist_dir(src_path);
                    let tx_dir = persist_dir.join("disk-tx");
                    let lock =
                        crate::history_engine::persist::acquire_persist_lock(&persist_dir)?;
                    recover_pending_disk_tx_if_present(&tx_dir, &allowed_roots_for_open)?;
                    Some(lock)
                } else {
                    None
                }
            } else {
                None
            }
        } else {
            None
        };

        let loaded_proj: Option<DotprojArchive> = if let Some(proj_bytes) =
            input.dotproj_bytes.filter(|b| !b.is_empty())
        {
            Some(DotprojArchive::from_bytes(&proj_bytes)?)
        } else if let Some(ref src_path) = normalized_source_path {
            if src_path.is_dir() && src_path.join("project.json").is_file() {
                Some(DotprojArchive::from_dir(src_path)?)
            } else if src_path.is_file()
                && src_path.extension().and_then(OsStr::to_str) == Some("dotproj")
            {
                let bytes = std::fs::read(src_path)
                    .map_err(|e| format!("read {}: {e}", src_path.display()))?;
                Some(DotprojArchive::from_bytes(&bytes)?)
            } else {
                None
            }
        } else {
            None
        };

        let mut persisted_design_states: BTreeMap<String, crate::workspace_store::DesignMetaState> =
            BTreeMap::new();
        let mut observed_project_manifest: Option<(crate::dotproj::DotprojManifest, String)> = None;
        let mut pc_allowed_dirs: Vec<PathBuf> = Vec::new();
        let mut pc_key_is_project_relative = false;
        if let Some(proj) = loaded_proj {
            if let Some(ref sp) = normalized_source_path {
                if sp.is_dir() && sp.join("project.json").is_file() {
                    if let Ok(raw_manifest_bytes) = std::fs::read(sp.join("project.json")) {
                        observed_project_manifest = Some((
                            proj.manifest.clone(),
                            sha256_hex(&raw_manifest_bytes),
                        ));
                    }
                    pc_allowed_dirs.push(Self::canonical_or_absolute(&sp.join("pc")));
                }
            }
            if input.title.is_none() {
                title = proj.manifest.title.clone();
            }
            if engine.is_none() {
                engine = proj.manifest.engine.clone();
            }
            if render_module_id.is_none() {
                render_module_id = proj.manifest.render_module_id.clone();
            }
            preview_png = proj.preview_png;
            assets = proj.assets;
            sources = proj.manifest.sources;
            sources_files = proj.sources_files;
            pc_entries = proj.manifest.pc_entries;
            pc_files = proj.pc_files;
            code_files = proj.code_files;
            engine_files = proj.engine_files;
            conversations = proj.conversation_logs;
            room_threads_json = proj.room_threads_json;
            room_messages_jsonl = proj.room_messages_jsonl;
            room_doodle_json = proj.room_doodle_json;
            project_fonts = proj.manifest.fonts;
            project_global_styles = proj.manifest.global_styles;
            project_assets_policy = proj.manifest.assets;
            project_targets = proj.manifest.targets;
            if let Some(ref sp) = session_source_path {
                if sp.is_dir() {
                    project_root = Some(sp.clone());
                    code_root_dir = Some(sp.join("code"));
                    engines_root_dir = Some(sp.join("engines"));
                }
            }
            for entry in &proj.manifest.designs {
                if let Some(raw) = proj.design_bundles.get(&entry.id) {
                    let mut design =
                        design_from_dotwork_bytes(raw, Some(&entry.id), Some(&entry.name))?;
                    // M26 (`P0-8`): Restore persisted per-design metadata committed to `project.json`.
                    if let Some(ds) = proj.manifest.design_states.get(&design.id) {
                        design.params = ds.params.clone();
                        design.roles = ds.roles.clone();
                        design.scene = ds.scene.clone();
                        design.active_trigger = ds.active_trigger.clone();
                    }
                    designs.push(design);
                }
            }
            persisted_design_states.extend(proj.manifest.design_states);
            if let Some(active) = proj.manifest.active_design_id {
                if designs.iter().any(|d| d.id == active) || designs.is_empty() {
                    active_design_id = active;
                }
            }
        } else if let Some(dw_bytes) = input.dotwork_bytes.filter(|b| !b.is_empty()) {
            let stem = input
                .filename
                .as_deref()
                .and_then(|f| Path::new(f).file_stem().and_then(OsStr::to_str))
                .map(str::to_string);
            let design = design_from_dotwork_bytes(&dw_bytes, stem.as_deref(), stem.as_deref())?;
            if input.title.is_none() {
                title = design.name.clone();
            }
            active_design_id = design.id.clone();
            designs.push(design);
        } else if let Some(ref src_path) = normalized_source_path {
            if src_path.is_file() && src_path.extension().and_then(OsStr::to_str) == Some("pc") {
                let src_canon = std::fs::canonicalize(src_path)
                    .unwrap_or_else(|_| src_path.to_path_buf());
                let roots = self.allowed_roots();
                let mut loader = paperclip::resolver::PackageFileLoader::for_path(&src_canon);
                if !roots.is_empty() {
                    loader = loader.with_allowed_roots(roots);
                }
                let graph = paperclip::PcGraph::load(&src_canon.to_string_lossy(), &loader)?;
                let target_str = graph.entry_doc()?.effective_target().to_string();
                // Compute common ancestor across entry + all transitive imported `.pc` files so
                // relative imports (including `../../themes/midnight.pc`) resolve cleanly inside `pc/`.
                let mut common_root = src_canon
                    .parent()
                    .unwrap_or_else(|| Path::new("."))
                    .to_path_buf();
                let mut doc_canons: Vec<(PathBuf, String)> = Vec::new();
                for doc_path_str in graph.documents.keys() {
                    let dp = Path::new(doc_path_str);
                    if let Ok(raw) = std::fs::read_to_string(dp) {
                        let dp_canon = std::fs::canonicalize(dp).unwrap_or_else(|_| dp.to_path_buf());
                        if let Some(parent) = dp_canon.parent() {
                            while !parent.starts_with(&common_root) {
                                if !common_root.pop() {
                                    break;
                                }
                            }
                        }
                        doc_canons.push((dp_canon, raw));
                    }
                }
                let rel_for = |p: &Path| -> String {
                    p.strip_prefix(&common_root)
                        .ok()
                        .map(|r| r.to_string_lossy().replace('\\', "/"))
                        .filter(|s| !s.is_empty())
                        .unwrap_or_else(|| {
                            p.file_name()
                                .and_then(OsStr::to_str)
                                .unwrap_or("main.pc")
                                .to_string()
                        })
                };
                let entry_rel = rel_for(&src_canon);
                pc_root_dir = Some(common_root.clone());
                let stem_id = src_path
                    .file_stem()
                    .and_then(OsStr::to_str)
                    .unwrap_or("main")
                    .to_string();
                for (dp_canon, raw) in doc_canons {
                    let rel = rel_for(&dp_canon);
                    pc_files.entry(rel).or_insert(raw);
                }
                if let Ok(raw_pc) = std::fs::read_to_string(src_path) {
                    pc_files.entry(entry_rel.clone()).or_insert(raw_pc);
                }
                pc_entries.push(PcEntrypoint {
                    id: stem_id.clone(),
                    path: entry_rel,
                    target: target_str.clone(),
                    label: stem_id.clone(),
                    active: true,
                });

                // Always seed sibling `code/` and sibling/ancestor `engines/` for EVERY `.pc` session
                // so HTML SPAs with `script(src: "./code/*.ts")` AND cross-target `<Mount>` child engines
                // hydrate seamlessly regardless of the entry file's target!
                if let Some(src_dir) = src_canon.parent() {
                    let code_root = src_dir.join("code");
                    code_root_dir = Some(code_root.clone());
                    let code_not_symlink = std::fs::symlink_metadata(&code_root)
                        .map(|m| !m.file_type().is_symlink() && m.is_dir())
                        .unwrap_or(false);
                    if code_not_symlink && self.check_path_allowed(&code_root).is_ok() {
                        let mut stack = vec![code_root.clone()];
                        while let Some(dir) = stack.pop() {
                            let Ok(rd) = std::fs::read_dir(&dir) else { continue };
                            for entry in rd.flatten() {
                                let p = entry.path();
                                let Ok(meta) = std::fs::symlink_metadata(&p) else { continue };
                                if meta.file_type().is_symlink() || self.check_path_allowed(&p).is_err() {
                                    continue;
                                }
                                if meta.is_dir() {
                                    stack.push(p);
                                } else if meta.is_file() {
                                    if let Ok(rel) = p.strip_prefix(&code_root) {
                                        let key = rel.to_string_lossy().replace('\\', "/");
                                        if let Ok(text) = std::fs::read_to_string(&p) {
                                            code_files.entry(key).or_insert(text);
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                let mut candidate_engines_roots: Vec<PathBuf> = Vec::new();
                for anc in src_canon.ancestors().take(4) {
                    if self.check_path_allowed(anc).is_err() {
                        break;
                    }
                    if anc.file_name().and_then(OsStr::to_str) == Some("engines")
                        && std::fs::symlink_metadata(anc)
                            .map(|m| !m.file_type().is_symlink() && m.is_dir())
                            .unwrap_or(false)
                    {
                        candidate_engines_roots.push(anc.to_path_buf());
                        break;
                    }
                    let sub = anc.join("engines");
                    if std::fs::symlink_metadata(&sub)
                        .map(|m| !m.file_type().is_symlink() && m.is_dir())
                        .unwrap_or(false)
                        && self.check_path_allowed(&sub).is_ok()
                    {
                        candidate_engines_roots.push(sub);
                        break;
                    }
                }
                if let Some(first_eng_root) = candidate_engines_roots.first() {
                    engines_root_dir = Some(first_eng_root.clone());
                }
                for eng_root in candidate_engines_roots {
                    let mut stack = vec![eng_root.clone()];
                    while let Some(dir) = stack.pop() {
                        let Ok(rd) = std::fs::read_dir(&dir) else { continue };
                        for entry in rd.flatten() {
                            let p = entry.path();
                            let Ok(meta) = std::fs::symlink_metadata(&p) else { continue };
                            if meta.file_type().is_symlink() || self.check_path_allowed(&p).is_err() {
                                continue;
                            }
                            if meta.is_dir() {
                                stack.push(p);
                            } else if meta.is_file() {
                                if let Ok(rel) = p.strip_prefix(&eng_root) {
                                    let key = rel.to_string_lossy().replace('\\', "/");
                                    if let Ok(text) = std::fs::read_to_string(&p) {
                                        engine_files.entry(key).or_insert(text);
                                    }
                                }
                            }
                        }
                    }
                }

                if target_str == "dotwork/brushwork" {
                    let book = dotwork_paperclip::lower_book(&graph, None)?;
                    if input.title.is_none() {
                        if let Some(ref bname) = book.name {
                            title = bname.clone();
                        }
                    }
                    engine = Some("particle".to_string());
                    assets.insert("book.json".to_string(), book.to_json().into_bytes());
                } else if target_str == "html" || target_str == "any" {
                    if input.title.is_none() {
                        if let Some(stem) = src_path.file_stem().and_then(OsStr::to_str) {
                            title = stem.to_string();
                        }
                    }
                    if engine.is_none() {
                        engine = Some("html".to_string());
                    }
                } else if target_str == "dotwork/skin" {
                    let packed = load_or_compile_source(src_path)?;
                    let stem = src_path
                        .file_stem()
                        .and_then(OsStr::to_str)
                        .unwrap_or("design");
                    let design = design_from_packed(packed, Some(stem), None)?;
                    if input.title.is_none() {
                        title = design.name.clone();
                    }
                    if engine.is_none() {
                        engine = Some("render-module".to_string());
                    }
                    if render_module_id.is_none() {
                        render_module_id = Some(design.id.clone());
                    }
                    active_design_id = design.id.clone();
                    designs.push(design);
                } else {
                    if input.title.is_none() {
                        title = stem_id;
                    }
                    if engine.is_none() {
                        engine = Some(target_str.clone());
                    }
                }
            } else if src_path.is_dir() && !src_path.join(dotwork_runtime::schema::skin::SKIN_FILE).is_file() {
                // Implicit plain React / Vite workspace folder mode (zero `project.json` required!).
                // Loads any `.pc` files under `pc/` if present, and still opens cleanly even with
                // zero `.pc` files so Live Design Bar, Draft Takes, Runtime Error Collector, and
                // MCP attach to any Vite/React repo out of the box.
                let canon_dir = std::fs::canonicalize(src_path).unwrap_or_else(|_| src_path.to_path_buf());
                project_root = Some(canon_dir.clone());
                code_root_dir = Some(canon_dir.clone());
                engines_root_dir = Some(canon_dir.join("engines"));
                if input.title.is_none() {
                    if let Some(stem) = canon_dir.file_name().and_then(OsStr::to_str) {
                        title = stem.to_string();
                    }
                }
                if engine.is_none() {
                    engine = Some("html".to_string());
                }
                let (_, dw_dir_cfg) = dotwork_env::load_confined_project_config(&canon_dir);
                let configured_dirs: Vec<PathBuf> = dw_dir_cfg
                    .paperclip
                    .dirs
                    .iter()
                    .filter_map(|raw| {
                        let clean = raw.trim().trim_start_matches("./").trim_end_matches('/');
                        if clean.is_empty() || clean == "." {
                            return Some(canon_dir.clone());
                        }
                        if has_parent_dir_component(Path::new(clean)) {
                            return None;
                        }
                        Some(canon_dir.join(clean))
                    })
                    .collect();
                // M26 (`P1-13`): Canonical PC identity shared with Vite/bundler-core:
                // - Multi-dir `dotwork.toml` (`dirs.len() > 1`): `pc_root_dir = canon_dir` and
                //   canonical project-relative keys `pc/<dir>/<rel>` so identically named files
                //   across sibling dirs (`src/designA/widget.pc` vs `src/designB/widget.pc`) never
                //   collide.
                // - Single-dir custom `dirs = ["src/design"]`: `pc_root_dir = canon_dir/src/design`
                //   with dir-relative keys.
                // - Default (no `dirs`): `canon_dir/pc` with dir-relative keys.
                let (scan_dirs, strip_base): (Vec<PathBuf>, PathBuf) = if configured_dirs.len() > 1 {
                    pc_root_dir = Some(canon_dir.clone());
                    pc_key_is_project_relative = true;
                    pc_allowed_dirs = configured_dirs
                        .iter()
                        .map(|d| Self::canonical_or_absolute(d))
                        .collect();
                    (configured_dirs, canon_dir.clone())
                } else if configured_dirs.len() == 1 {
                    let only = configured_dirs[0].clone();
                    if only != canon_dir.join("pc") {
                        pc_root_dir = Some(only.clone());
                    }
                    pc_allowed_dirs = vec![Self::canonical_or_absolute(&only)];
                    (vec![only.clone()], only)
                } else {
                    let pc_sub = canon_dir.join("pc");
                    pc_allowed_dirs = vec![Self::canonical_or_absolute(&pc_sub)];
                    (vec![pc_sub.clone()], pc_sub)
                };
                let configured_entries: Vec<String> = dw_dir_cfg
                    .paperclip
                    .entries
                    .iter()
                    .map(|e| {
                        let trimmed = e.trim().trim_start_matches("./");
                        if scan_dirs.len() > 1 {
                            trimmed.to_string()
                        } else {
                            trimmed.trim_start_matches("pc/").to_string()
                        }
                    })
                    .collect();
                let mut pc_paths_found: Vec<PathBuf> = Vec::new();
                for scan_root in &scan_dirs {
                    let safe = std::fs::symlink_metadata(scan_root)
                        .map(|m| !m.file_type().is_symlink() && m.is_dir())
                        .unwrap_or(false);
                    if !safe || self.check_path_allowed(scan_root).is_err() {
                        continue;
                    }
                    let mut stack = vec![scan_root.clone()];
                    while let Some(dir) = stack.pop() {
                        let Ok(rd) = std::fs::read_dir(&dir) else { continue };
                        for entry in rd.flatten() {
                            let p = entry.path();
                            let Ok(meta) = std::fs::symlink_metadata(&p) else { continue };
                            if meta.file_type().is_symlink() || self.check_path_allowed(&p).is_err() {
                                continue;
                            }
                            if meta.is_dir() {
                                stack.push(p);
                            } else if meta.is_file() && p.extension().and_then(OsStr::to_str) == Some("pc") {
                                pc_paths_found.push(p);
                            }
                        }
                    }
                }
                pc_paths_found.sort();
                pc_paths_found.dedup();
                if !pc_paths_found.is_empty() {
                    for p in pc_paths_found {
                        if let (Ok(rel), Ok(text)) = (p.strip_prefix(&strip_base), std::fs::read_to_string(&p)) {
                            let key = rel.to_string_lossy().replace('\\', "/");
                            let parsed = paperclip::parse_document(&text, &key).ok();
                            let target = parsed
                                .as_ref()
                                .map(|d| d.effective_target().to_string())
                                .unwrap_or_else(|| "html".to_string());
                            let stem = p
                                .file_stem()
                                .and_then(OsStr::to_str)
                                .unwrap_or("main")
                                .to_string();
                            pc_entries.push(PcEntrypoint {
                                id: stem.clone(),
                                label: stem,
                                path: key.clone(),
                                target,
                                active: false,
                            });
                            pc_files.insert(key, text);
                        }
                    }
                    // Pick the active entry deterministically:
                    // 1) First match in `dotwork.toml` `entries = [...]`
                    // 2) Else first `.pc` file with at least one rendered component (`render ...`)
                    // 3) Else first `.pc` file overall
                    let chosen_idx = configured_entries
                        .iter()
                        .find_map(|want| pc_entries.iter().position(|e| e.path == *want))
                        .or_else(|| {
                            pc_entries.iter().position(|e| {
                                pc_files
                                    .get(&e.path)
                                    .and_then(|src| paperclip::parse_document(src, &e.path).ok())
                                    .is_some_and(|doc| {
                                        doc.components.iter().any(|c| c.render.is_some())
                                    })
                            })
                        })
                        .or_else(|| (!pc_entries.is_empty()).then_some(0));
                    if let Some(idx) = chosen_idx {
                        pc_entries[idx].active = true;
                    }
                }
            } else {
                let packed = load_or_compile_source(src_path)?;
                let stem = src_path
                    .file_stem()
                    .and_then(OsStr::to_str)
                    .unwrap_or("design");
                let design = design_from_packed(packed, Some(stem), None)?;
                if input.title.is_none() {
                    title = design.name.clone();
                }
                active_design_id = design.id.clone();
                designs.push(design);
            }
        }

        if active_design_id.is_empty() {
            if let Some(first) = designs.first() {
                active_design_id = first.id.clone();
            }
        }

        let mut workspace = WorkspaceDocumentStore::new(ProjectMetaState::default());

        // Ambiently hydrate real Git commit history (+ local Git branches as DAG Takes!) when
        // opening a disk-backed project inside a Git repository (read-only, zero `.git` mutation).
        let git_probe_dir: Option<PathBuf> = project_root.clone().or_else(|| {
            session_source_path.as_ref().map(|p| {
                if p.is_dir() {
                    p.clone()
                } else {
                    p.parent().map(Path::to_path_buf).unwrap_or_else(|| p.clone())
                }
            })
        });
        let git_hydrated = git_probe_dir
            .as_deref()
            .and_then(|dir| {
                crate::history_engine::load_git_history_into_store(
                    dir,
                    workspace.history_mut(),
                    &crate::history_engine::GitHistoryOptions::default(),
                )
                .ok()
                .flatten()
            })
            .is_some();

        if git_hydrated {
            // Preserve live disk working-tree truth cleanly on top of Git HEAD if uncommitted edits exist!
            let mut wt_ops = Vec::new();
            let live_view = workspace.history().live_view();
            for (k, v) in &sources_files {
                let p = format!("sources/{k}");
                if live_view.read_bytes(&p).as_deref() != Some(v.as_slice()) {
                    wt_ops.push(crate::workspace_store::DocOp::PutBlob {
                        path: p,
                        bytes: v.clone(),
                        media_type: None,
                        retention: Some(RetentionPolicy::ImmutableSource),
                    });
                }
            }
            for (k, v) in &pc_files {
                let p = format!("pc/{k}");
                if live_view.read_text(&p).as_deref() != Some(v.as_str()) {
                    wt_ops.push(crate::workspace_store::DocOp::PutText {
                        path: p,
                        content: v.clone(),
                        media_type: None,
                        retention: Some(RetentionPolicy::Versioned),
                    });
                }
            }
            for (k, v) in &code_files {
                let p = format!("code/{k}");
                if live_view.read_text(&p).as_deref() != Some(v.as_str()) {
                    wt_ops.push(crate::workspace_store::DocOp::PutText {
                        path: p,
                        content: v.clone(),
                        media_type: None,
                        retention: Some(RetentionPolicy::Versioned),
                    });
                }
            }
            for (k, v) in &engine_files {
                let p = format!("engines/{k}");
                if live_view.read_text(&p).as_deref() != Some(v.as_str()) {
                    wt_ops.push(crate::workspace_store::DocOp::PutText {
                        path: p,
                        content: v.clone(),
                        media_type: None,
                        retention: Some(RetentionPolicy::Versioned),
                    });
                }
            }
            for (k, v) in &assets {
                let p = format!("assets/{k}");
                if live_view.read_bytes(&p).as_deref() != Some(v.as_slice()) {
                    wt_ops.push(crate::workspace_store::DocOp::PutBlob {
                        path: p,
                        bytes: v.clone(),
                        media_type: None,
                        retention: Some(RetentionPolicy::Versioned),
                    });
                }
            }
            if let Some(ref prev) = preview_png {
                if live_view.read_bytes("preview.png").as_deref() != Some(prev.as_slice()) {
                    wt_ops.push(crate::workspace_store::DocOp::PutBlob {
                        path: "preview.png".to_string(),
                        bytes: prev.clone(),
                        media_type: Some("image/png".to_string()),
                        retention: Some(RetentionPolicy::Versioned),
                    });
                }
            }
            if !wt_ops.is_empty() {
                let mut tx = crate::workspace_store::WorkspaceTransaction::new(
                    "working-tree",
                    "designer",
                    "Working tree (uncommitted)",
                );
                tx.ops = wt_ops;
                let _ = workspace.history_mut().commit_tx(
                    tx,
                    crate::history_engine::BeatKind::Edit,
                    true,
                    None,
                );
            }
        } else {
            workspace.seed_batch(|b| {
                for (k, v) in &sources_files {
                    let _ = b.seed_blob(
                        &format!("sources/{k}"),
                        v,
                        None,
                        Some(RetentionPolicy::ImmutableSource),
                    );
                }
                for (k, v) in &pc_files {
                    let _ = b.seed_text(&format!("pc/{k}"), v, Some(RetentionPolicy::Versioned));
                }
                for (k, v) in &code_files {
                    let _ = b.seed_text(&format!("code/{k}"), v, Some(RetentionPolicy::Versioned));
                }
                for (k, v) in &engine_files {
                    let _ = b.seed_text(&format!("engines/{k}"), v, Some(RetentionPolicy::Versioned));
                }
                for (k, v) in &assets {
                    let _ = b.seed_blob(&format!("assets/{k}"), v, None, Some(RetentionPolicy::Versioned));
                }
                if let Some(ref prev) = preview_png {
                    let _ = b.seed_blob("preview.png", prev, Some("image/png"), Some(RetentionPolicy::Versioned));
                }
            });
        }

        let mut room = RoomState::new();
        if room_threads_json.is_some() || room_messages_jsonl.is_some() {
            room.hydrate_from_encoded(room_threads_json.as_deref(), room_messages_jsonl.as_deref());
        }
        if !conversations.is_empty() {
            room.hydrate_from_legacy(&conversations);
        }
        let mut doodle = crate::doodle::DoodleBoard::new();
        if let Some(ref raw) = room_doodle_json {
            doodle.hydrate_from_json(raw);
        }
        if let Some(ref sp) = session_source_path {
            room.load_from_dotproj_dir(sp);
            doodle.load_from_dotproj_dir(sp);
            let dw_cfg = paperclip::DotworkProjectConfig::load(sp);
            let cfg_allowed = dw_cfg
                .config_path
                .as_ref()
                .map(|p| self.check_path_allowed(p).is_ok())
                .unwrap_or_else(|| self.check_path_allowed(&dw_cfg.root_dir).is_ok());
            if project_root.is_none() {
                if cfg_allowed && self.check_path_allowed(&dw_cfg.root_dir).is_ok() {
                    project_root = Some(dw_cfg.root_dir.clone());
                } else {
                    let fallback = if sp.is_dir() {
                        Some(sp.clone())
                    } else {
                        sp.parent().map(Path::to_path_buf)
                    };
                    if let Some(fb) = fallback.filter(|p| self.check_path_allowed(p).is_ok()) {
                        project_root = Some(fb);
                    }
                }
            }
            if cfg_allowed {
                if project_fonts.is_empty() && !dw_cfg.paperclip.fonts.is_empty() {
                    project_fonts = dw_cfg.paperclip.fonts;
                }
                if project_global_styles.is_empty() && !dw_cfg.paperclip.global_styles.is_empty() {
                    project_global_styles = dw_cfg.paperclip.global_styles;
                }
                if project_assets_policy.is_none() && dw_cfg.config_path.is_some() {
                    project_assets_policy = Some(dw_cfg.paperclip.assets);
                }
                if project_targets.is_empty() && !dw_cfg.paperclip.targets.is_empty() {
                    project_targets = dw_cfg.paperclip.targets;
                }
            }
        }

        let incarnation = self.next_incarnation.fetch_add(1, Ordering::Relaxed);
        let stage_project_root = project_root.clone();
        let mut session = Session {
            id: id.clone(),
            incarnation,
            manifest_version: 1,
            projection_gen: 0,
            title,
            engine,
            render_module_id,
            source_path: session_source_path,
            project_root,
            project_fonts,
            project_global_styles,
            project_assets_policy,
            project_targets,
            epoch: 1,
            rev: 1,
            active_design_id,
            designs,
            removed_designs: BTreeMap::new(),
            sources,
            pc_entries,
            workspace,
            html_cache: BTreeMap::new(),
            live_html_cache: BTreeMap::new(),
            compile_cache: BTreeMap::new(),
            draft_compile_cache: CloneableMutex::new(BTreeMap::new()),
            pc_ast_cache: CloneableMutex::new(paperclip::ParsedDocCache::new()),
            diagnostics_cache: CloneableMutex::new(BTreeMap::new()),
            mount_index: crate::engine_policy::MountDependencyIndex::default(),
            streaming_pc_buffers: BTreeMap::new(),
            stream_slot_gens: BTreeMap::new(),
            committing_stream_slots: std::collections::BTreeSet::new(),
            last_streaming_overlay_emit_ms: BTreeMap::new(),
            room,
            focus: StudioFocus::default(),
            roster: CloneableRwLock::new(SessionRoster::new()),
            doodle,
            staging: StagingSet::default(),
            reconciler: SessionReconciler::new(),
            recent_studio_pc_hashes: BTreeMap::new(),
            pc_incarnations: dotwork_workspace_core::PcIncarnationHistory::new(),
            last_flushed_disk_pc: BTreeMap::new(),
            last_git_head: None,
            preview_cache: crate::streaming::PreviewCache::new(),
            outbox: Arc::new(crate::projection::OutboxDispatcher::new(
                self.authority_instance_id.clone(),
                id.clone(),
                incarnation,
                self.events.clone(),
            )),
            runtime_errors: std::collections::VecDeque::new(),
            draft_disk_baselines: BTreeMap::new(),
            beat_disk_baselines: BTreeMap::new(),
            beat_host_disk_images: BTreeMap::new(),
            removed_pc_companions: BTreeMap::new(),
            tracked_companion_disk_fps: BTreeMap::new(),
            initial_host_disk_fps: BTreeMap::new(),
            initial_host_scan_complete: false,
            initial_host_unscanned_files: std::collections::BTreeSet::new(),
            initial_host_unscanned_dirs: std::collections::BTreeSet::new(),
            draft_pending_deletes: BTreeMap::new(),
            last_disk_flushed_non_pc: BTreeMap::new(),
            draft_requested_scopes: BTreeMap::new(),
            draft_hydrated_meta_conflicts: BTreeMap::new(),
            beat_hydrated_meta_conflicts: BTreeMap::new(),
            startup_disposition: dotwork_workspace_store::StartupDisposition::FreshNoHead,
            persisted_drafts_hydrated: false,
            persisted_draft_needs_full_rewrite: false,
            persisted_draft_generation: 0,
            persisted_draft_head_exists: false,
            pc_root_dir,
            pc_allowed_dirs,
            single_file_watched_pc_rels: std::collections::BTreeSet::new(),
            watched_disk_pc_rels: std::collections::BTreeSet::new(),
            admitted_deep_disk_pc_rels: std::collections::BTreeSet::new(),
            admitted_deep_disk_code_paths: std::collections::BTreeSet::new(),
            watched_disk_code_fps: BTreeMap::new(),
            pc_key_is_project_relative,
            observed_project_manifest,
            code_root_dir,
            engines_root_dir,
            is_inline_archive,
            managed_web_stage: None,
            last_style_id: None,
        };
        session.last_git_head = read_git_head_for_path(
            session.source_path.as_deref().or(session.project_root.as_deref()),
        );
        let mut initial_pc_files = session.workspace.text_map_under("pc/");
        if let Some(pc_base) = session.pc_disk_base_dir() {
            // P1-2 + P1-3 + M27 (`P1-1`): Re-scan configured `.pc` directories AND acquire sorted
            // `PhysicalDestLocks` across ALL discovered + fresh `.pc` files so concurrent first
            // publications cannot leave a mixed inventory, propagating read/UTF-8/commit failures!
            let mut startup_dsts: std::collections::BTreeSet<PathBuf> =
                std::collections::BTreeSet::new();
            let mut rel_to_canon: BTreeMap<String, PathBuf> = BTreeMap::new();
            for rel in initial_pc_files.keys() {
                let canon_pc = Self::canonical_or_absolute(&pc_base.join(rel));
                startup_dsts.insert(canon_pc.clone());
                rel_to_canon.insert(rel.clone(), canon_pc);
            }
            // Re-discover any newly added `.pc` files inside authorized scan dirs before locking.
            if !session.pc_allowed_dirs.is_empty() && session.source_path.as_ref().is_some_and(|p| p.is_dir()) {
                let canon_base = Self::canonical_or_absolute(&pc_base);
                for scan_dir in &session.pc_allowed_dirs {
                    let safe = std::fs::symlink_metadata(scan_dir)
                        .map(|m| !m.file_type().is_symlink() && m.is_dir())
                        .unwrap_or(false);
                    if !safe || self.check_path_allowed(scan_dir).is_err() {
                        continue;
                    }
                    let mut stack = vec![scan_dir.clone()];
                    while let Some(d) = stack.pop() {
                        let Ok(rd) = std::fs::read_dir(&d) else { continue };
                        for entry in rd.flatten() {
                            let p = entry.path();
                            let Ok(meta) = std::fs::symlink_metadata(&p) else { continue };
                            if meta.file_type().is_symlink() || self.check_path_allowed(&p).is_err() {
                                continue;
                            }
                            if meta.is_dir() {
                                stack.push(p);
                            } else if meta.is_file() && p.extension().and_then(OsStr::to_str) == Some("pc") {
                                let canon_p = Self::canonical_or_absolute(&p);
                                if let Ok(rel_os) = canon_p.strip_prefix(&canon_base) {
                                    let rel_key = rel_os.to_string_lossy().replace('\\', "/");
                                    startup_dsts.insert(canon_p.clone());
                                    rel_to_canon.entry(rel_key).or_insert(canon_p);
                                }
                            }
                        }
                    }
                }
            }
            let _startup_dest_locks = dotwork_workspace_store::acquire_physical_dest_locks(&startup_dsts)?;
            let mut refresh_ops: Vec<DocOp> = Vec::new();
            let mut next_initial_pc = initial_pc_files.clone();
            for (rel, canon_pc) in &rel_to_canon {
                dotwork_workspace_store::check_no_unresolved_dest_owner_readonly(canon_pc)?;
                match std::fs::symlink_metadata(canon_pc) {
                    Ok(meta) if meta.file_type().is_symlink() => {
                        return Err(format!(
                            "Refusing symlink .pc file during startup load: {}",
                            canon_pc.display()
                        ));
                    }
                    Ok(meta) if meta.is_file() => {
                        let fresh_bytes = std::fs::read(canon_pc).map_err(|e| {
                            format!("Failed to read .pc file {} during startup: {e}", canon_pc.display())
                        })?;
                        let fresh_text = String::from_utf8(fresh_bytes).map_err(|e| {
                            format!("Non-UTF-8 .pc file {} during startup: {e}", canon_pc.display())
                        })?;
                        if initial_pc_files.get(rel).map(String::as_str) != Some(fresh_text.as_str()) {
                            refresh_ops.push(DocOp::PutText {
                                path: format!("pc/{rel}"),
                                content: fresh_text.clone(),
                                media_type: Some("text/plain".to_string()),
                                retention: Some(RetentionPolicy::Versioned),
                            });
                            next_initial_pc.insert(rel.clone(), fresh_text);
                        }
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                        if initial_pc_files.contains_key(rel) {
                            refresh_ops.push(DocOp::Delete {
                                path: format!("pc/{rel}"),
                            });
                            next_initial_pc.remove(rel);
                        }
                    }
                    Ok(_) => {
                        return Err(format!(
                            "Unexpected non-regular .pc target during startup: {}",
                            canon_pc.display()
                        ));
                    }
                    Err(e) => {
                        return Err(format!(
                            "Failed to stat .pc file {} during startup: {e}",
                            canon_pc.display()
                        ));
                    }
                }
            }
            if !refresh_ops.is_empty() {
                let mut refresh_tx = WorkspaceTransaction::new(
                    "system",
                    "user",
                    "Consistent startup snapshot",
                );
                refresh_tx.record_history = false;
                refresh_tx.ops = refresh_ops;
                session.workspace.commit(refresh_tx)?;
                initial_pc_files = next_initial_pc;
            }
        }
        let is_single_pc_session = session
            .source_path
            .as_ref()
            .is_some_and(|p| p.extension().and_then(OsStr::to_str) == Some("pc"));
        for (rel, src) in initial_pc_files {
            if is_single_pc_session {
                session.single_file_watched_pc_rels.insert(rel.clone());
            }
            if !session.is_archive_session() {
                session.watched_disk_pc_rels.insert(rel.clone());
                session.admitted_deep_disk_pc_rels.insert(rel.clone());
            }
            let sha = sha256_hex(src.as_bytes());
            session.last_flushed_disk_pc.insert(
                rel.clone(),
                DiskFlushedSnapshot {
                    rev: session.rev,
                    sha256: sha,
                    source: src.clone(),
                    flushed_at_ms: 0,
                    prev_source: None,
                },
            );
            session.record_pc_rev_snapshot(&rel, session.rev, src);
        }
        if !session.is_archive_session() {
            for (rel, src) in session.workspace.text_map_under("code/") {
                let full_key = format!("code/{rel}");
                session
                    .watched_disk_code_fps
                    .insert(full_key.clone(), sha256_hex(src.as_bytes()));
                session.admitted_deep_disk_code_paths.insert(full_key);
            }
            for (rel, src) in session.workspace.text_map_under("engines/") {
                let full_key = format!("engines/{rel}");
                session
                    .watched_disk_code_fps
                    .insert(full_key.clone(), sha256_hex(src.as_bytes()));
                session.admitted_deep_disk_code_paths.insert(full_key);
            }
        }
        // Seed initial companion (`.pc.tsx`/`.pc.css`) and bounded host-file disk baselines at
        // session open so post-open external edits to companions (P0-3) or host files (P1-3) are
        // detected fail-closed instead of silently overwritten!
        session.seed_initial_disk_baselines();
        let mut initial_meta = session.capture_meta();
        for (did, ds) in persisted_design_states {
            initial_meta.design_states.entry(did).or_insert(ds);
        }
        session.workspace.set_meta_silent(initial_meta);
        // Phase 3 (Contract 3.2): Run the `open_session`-ONLY startup classifier WHILE STILL
        // HOLDING `_startup_persist_lock` (zero gap between crash recovery, disk snapshot load,
        // and `head.json` inspection!).
        if let Some(anchor) = session.draft_persist_anchor().map(Path::to_path_buf) {
            let persist_dir = crate::sessions::live_draft::live_draft_persist_dir(&anchor);
            let canon_persist = Self::canonical_or_absolute(&persist_dir);
            match startup_persist_lock.take() {
                Some(lock) if lock.dir() == canon_persist => {
                    session.startup_disposition =
                        self.classify_and_hydrate_startup_locked(&mut session, &persist_dir, &lock);
                    drop(lock);
                }
                other => {
                    drop(other);
                    if let Ok(lock2) =
                        crate::history_engine::persist::acquire_persist_lock(&persist_dir)
                    {
                        session.startup_disposition = self.classify_and_hydrate_startup_locked(
                            &mut session,
                            &persist_dir,
                            &lock2,
                        );
                    }
                }
            }
        }
        drop(startup_persist_lock);
        let initial_rev = session.rev;
        id_reservation.commit(session);

        let managed_web_stage_res: Result<Option<Arc<dotwork_env::ManagedWebStage>>, String> =
            if let Some(ref root) = stage_project_root {
                let canon_root = std::fs::canonicalize(root).unwrap_or_else(|_| root.clone());
                let root_lock = {
                    let mut locks = self.spawning_web_stages.lock();
                    Arc::clone(
                        locks
                            .entry(canon_root.clone())
                            .or_insert_with(|| Arc::new(Mutex::new(()))),
                    )
                };
                let _single_flight = root_lock.lock();
                let existing = self
                    .managed_web_stages
                    .lock()
                    .get(&canon_root)
                    .and_then(|w| w.upgrade());
                if let Some(stage) = existing {
                    Ok(Some(stage))
                } else {
                    // Never prompt on interactive stdin inside `dotwork-server`.
                    let prep_opts = dotwork_env::PrepareOptions::non_interactive(
                        self.auto_trust.load(Ordering::Relaxed),
                        false,
                    );
                    let http_base = self.http_base.read().clone();
                    match dotwork_env::spawn_managed_web_stage(
                        &canon_root,
                        &prep_opts,
                        http_base.as_deref(),
                        Some(&id),
                    ) {
                        Ok(Some(stage)) => {
                            let arc = Arc::new(stage);
                            self.managed_web_stages
                                .lock()
                                .insert(canon_root, Arc::downgrade(&arc));
                            Ok(Some(arc))
                        }
                        Ok(None) => Ok(None),
                        Err(err) => Err(err),
                    }
                }
            } else {
                Ok(None)
            };

        let managed_web_stage = match managed_web_stage_res {
            Ok(stage) => stage,
            Err(err) => {
                self.sessions.remove(&id);
                return Err(err);
            }
        };

        let snap = {
            let mut guard = self.write_session(&id)?;
            let s = &mut *guard;
            s.managed_web_stage = managed_web_stage;
            s.snapshot_json()
        };
        self.emit(&id, "session_opened", initial_rev, json!({ "sessionId": id }));
        Ok((id, initial_rev, snap))
    }

    pub fn close_session(&self, session_id: &str) -> Result<(), String> {
        // Clone `Arc<OutboxDispatcher>` BEFORE removing the session so `session_closed` +
        // `Invalidation::SessionClosed` are ordered strictly after all prior durable frames!
        let outbox = self.try_read_session(session_id).map(|s| s.outbox.clone());
        let removed = self.sessions.remove(session_id);
        if removed.is_none() {
            return Err(format!("Session \"{session_id}\" not found."));
        }
        self.grants.revoke_workspace(session_id);
        self.mcp_channel_sessions
            .lock()
            .retain(|(sid, _), _| sid != session_id);
        self.surface_host_bindings
            .lock()
            .retain(|_, sid| sid != session_id);
        self.stall_breaker
            .lock()
            .clear_prefix(&format!("{session_id}:"));
        crate::surface_runner::close_session_runners(session_id);
        if let Some(outbox) = outbox {
            let _ = outbox.retire_with_session_closed();
        } else {
            self.emit(session_id, "session_closed", 0, json!({ "sessionId": session_id }));
        }
        Ok(())
    }

}
