//! Paperclip engine/target compilation, surface HTML rendering, and AST/node inspection.

use super::*;

impl SessionStore {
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
            crate::sessions::history::attach_view_companions_and_assets(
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
    fn load_pc_interface_graph(
        &self,
        session_id: &str,
        entry_path: Option<&str>,
    ) -> Result<
        (
            paperclip::PcGraph,
            BTreeMap<String, paperclip::ast::Document>,
            Vec<String>,
        ),
        String,
    > {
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
        Ok((graph, workspace_docs, mountable_targets))
    }

    pub fn pc_interface(
        &self,
        session_id: &str,
        entry_path: Option<&str>,
    ) -> Result<paperclip::GraphInterface, String> {
        let (graph, workspace_docs, mountable_targets) =
            self.load_pc_interface_graph(session_id, entry_path)?;
        let target_refs: Vec<&str> = mountable_targets.iter().map(String::as_str).collect();
        let schemas = dotwork_paperclip::dotwork_schema_registry();
        paperclip::infer_workspace_graph_interface_with_schemas(
            &graph,
            &workspace_docs,
            &target_refs,
            &schemas,
        )
    }

    /// Infer [`paperclip::GraphInterface`] serialized as JSON with canonical per-token declaration
    /// identity (`file` + `declaredName`) attached directly from the parsed [`paperclip::PcGraph`]
    /// so Studio FieldLock paths address the exact declaring file & authored token segments (`R3-P1-05`).
    pub fn pc_interface_json(
        &self,
        session_id: &str,
        entry_path: Option<&str>,
    ) -> Result<serde_json::Value, String> {
        let (graph, workspace_docs, mountable_targets) =
            self.load_pc_interface_graph(session_id, entry_path)?;
        let target_refs: Vec<&str> = mountable_targets.iter().map(String::as_str).collect();
        let schemas = dotwork_paperclip::dotwork_schema_registry();
        let iface = paperclip::infer_workspace_graph_interface_with_schemas(
            &graph,
            &workspace_docs,
            &target_refs,
            &schemas,
        )?;
        super::token_origins::enrich_interface_json_with_token_origins(&graph, &iface)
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
}
