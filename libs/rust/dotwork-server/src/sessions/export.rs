use super::*;

impl SessionStore {
    pub fn import_dotwork(
        &self,
        session_id: &str,
        bytes: &[u8],
        filename: Option<&str>,
        activate: bool,
    ) -> Result<(u64, Value), String> {
        let stem = filename
            .and_then(|f| Path::new(f).file_stem().and_then(OsStr::to_str))
            .unwrap_or("imported");
        let mut design = design_from_dotwork_bytes(bytes, Some(stem), None)?;

        let (rev, snap, design_id) = {
            let mut guard = self.sessions.write();
            let s = guard
                .get_mut(session_id)
                .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
            // Ensure unique id inside this session if importing another copy.
            if s.designs.iter().any(|d| d.id == design.id) {
                let mut idx = 2usize;
                let base = design.id.clone();
                while s.designs.iter().any(|d| d.id == format!("{base}-{idx}")) {
                    idx += 1;
                }
                design.id = format!("{base}-{idx}");
            }
            let design_id = design.id.clone();
            s.designs.push(design);
            if activate || s.active_design_id.is_empty() {
                s.active_design_id = design_id.clone();
            }
            s.rev += 1;
            (s.rev, s.snapshot_json(), design_id)
        };

        self.emit(
            session_id,
            "dotwork_imported",
            rev,
            json!({ "designId": design_id, "rev": rev }),
        );
        Ok((rev, snap))
    }

    pub fn export_dotwork(
        &self,
        session_id: &str,
        design_id: Option<&str>,
        targets: Option<Vec<String>>,
    ) -> Result<ExportedDotwork, String> {
        let platforms = match targets {
            Some(list) if !list.is_empty() => {
                Some(parse_platforms(&list.join(",")).map_err(|e| e.to_string())?)
            }
            _ => None,
        };

        // Snapshot the Book (lowered from the live `.pc`, hydrated from the workspace) and the
        // bytes it names under the lock; the canonical compiler runs after it is released.
        // If the caller asked for a specific existing `design_id`, export that design instead.
        let brushwork_export = {
            let guard = self.sessions.read();
            let s = guard
                .get(session_id)
                .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
            let explicit_design = design_id
                .filter(|id| !id.is_empty())
                .is_some_and(|id| s.designs.iter().any(|d| d.id == id));
            if explicit_design {
                None
            } else {
                brushwork_export_source(s, &self.allowed_roots())?
            }
        };

        if let Some(source) = brushwork_export {
            let behavior_js = self.bundle_session_behavior_js(session_id)?;
            return pack_brushwork_book(
                &source.title,
                source.book,
                &source.images,
                source.poster_png.as_deref(),
                behavior_js.as_deref(),
                platforms,
            );
        }

        let design = {
            let guard = self.sessions.read();
            let s = guard
                .get(session_id)
                .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
            let target_id = design_id
                .filter(|id| !id.is_empty())
                .unwrap_or(s.active_design_id.as_str());
            s.designs
                .iter()
                .find(|d| d.id == target_id)
                .cloned()
                .ok_or_else(|| format!("Design \"{target_id}\" not found in session \"{session_id}\"."))?
        };

        let mut remix = Remix {
            platforms,
            scene: design.scene.clone(),
            ..Remix::default()
        };
        for (k, v) in &design.params {
            remix.params.insert(k.clone(), v.clone());
        }
        for (k, hex) in &design.roles {
            remix.roles.insert(k.clone(), hex.clone());
        }
        for (slot_id, (mime, bytes)) in &design.slot_assets {
            remix.slots.insert(
                slot_id.clone(),
                SlotFill::Asset { mime_type: mime.clone(), bytes: bytes.clone() },
            );
        }

        let needs_remix = !remix.params.is_empty()
            || !remix.roles.is_empty()
            || !remix.slots.is_empty()
            || remix.scene.is_some()
            || remix.platforms.is_some();

        let mut final_packed = if needs_remix {
            match compile(&design.packed, &remix, &Runners::new()) {
                Ok((remixed, _)) => remixed,
                // If shader stage requires an external runner not attached, fall back to updating config directly.
                Err(_) => {
                    let mut fallback = design.packed.clone();
                    let targets: HashMap<String, (String, String)> = fallback
                        .bundle
                        .skin
                        .document
                        .interface
                        .params
                        .iter()
                        .map(|p| (p.id.clone(), (p.target.node.clone(), p.target.param.clone())))
                        .collect();
                    for (k, v) in &design.params {
                        if let Some((node_id, param_id)) = targets.get(k) {
                            fallback
                                .bundle
                                .config
                                .params
                                .entry(node_id.clone())
                                .or_default()
                                .insert(param_id.clone(), v.clone());
                        }
                    }
                    for (k, hex) in &design.roles {
                        fallback.bundle.config.roles.insert(k.clone(), hex.clone());
                    }
                    if let Some(ref sc) = design.scene {
                        fallback.bundle.config.scene = Some(sc.clone());
                    }
                    fallback
                }
            }
        } else {
            design.packed.clone()
        };

        if let Some(behavior_js) = self.bundle_session_behavior_js(session_id)? {
            final_packed.add_script(
                dotwork_runtime::schema::ScriptRole::Behavior,
                dotwork_compiler::export::container::BEHAVIOR_ENTRY,
                behavior_js,
                None,
            );
        }

        let bytes = final_packed
            .to_bytes(Container::Auto)
            .map_err(|e| format!("pack .dotwork: {e}"))?;
        let filename = format!("{}.dotwork", design.id);
        let skin_hash = final_packed.bundle.skin_hash.clone();
        Ok(ExportedDotwork { filename, skin_hash, bytes })
    }

    /// Export the active design's canonical `dotwork.skin/v1` recipe (with live session param
    /// overrides baked in as defaults) into clean formatted Paperclip `.pc` source.
    pub fn export_paperclip_source(
        &self,
        session_id: &str,
        design_id: Option<&str>,
    ) -> Result<String, String> {
        let guard = self.sessions.read();
        let s = guard
            .get(session_id)
            .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
        let d = match design_id.filter(|id| !id.is_empty()) {
            Some(id) => s
                .designs
                .iter()
                .find(|d| d.id == id)
                .ok_or_else(|| format!("Design \"{id}\" not found."))?,
            None => s
                .active_design()
                .ok_or_else(|| "No design loaded in this session.".to_string())?,
        };
        let schema_skin = d
            .packed
            .bundle
            .skin
            .recipe
            .as_ref()
            .or_else(|| d.packed.bundle.skin.unknown.get(RECIPE_KEY))
            .and_then(|v| Skin::from_value(v.clone()).ok())
            .ok_or_else(|| "Active design does not contain a canonical dotwork.skin/v1 recipe.".to_string())?;
        let mut skin = schema_skin
            .to_core()
            .map_err(|e| format!("convert skin to core IR: {e}"))?;
        // Apply live session param overrides onto param defaults so exported `.pc` matches current Studio state
        for param in &mut skin.params {
            if let Some(val) = d.params.get(&param.id) {
                param.default = val.clone();
            } else if let Some(ref role) = param.role {
                if let Some(hex) = d.roles.get(role) {
                    param.default = Value::String(hex.clone());
                }
            }
        }
        let pc_doc = dotwork_paperclip::skin_to_pc(&skin);
        Ok(paperclip::serialize_document(&pc_doc))
    }

    /// Compute the default export filename for a session + format without rendering anything yet.
    pub fn suggested_export_filename(
        &self,
        session_id: &str,
        format: ExportFormat,
    ) -> Result<String, String> {
        let guard = self.sessions.read();
        let s = guard
            .get(session_id)
            .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
        let stem = s
            .active_design()
            .map(|d| d.id.clone())
            .filter(|id| !id.is_empty())
            .unwrap_or_else(|| slug_stem(&s.title));
        let ext = format.extension();
        Ok(match format {
            ExportFormat::SpriteSheet => format!("{stem}-sprite.png"),
            ExportFormat::SvgGlyph => format!("{stem}-glyph.svg"),
            _ => format!("{stem}.{ext}"),
        })
    }

    /// Emit live frame-capture progress from an attached Studio WebSocket into `export_progress`.
    pub fn emit_capture_progress(&self, session_id: &str, completed: usize, total: usize) {
        let active = {
            self.active_exports
                .lock()
                .get(session_id)
                .cloned()
        };
        if let Some((export_id, format)) = active {
            let frac = if total > 0 {
                (completed as f32 / total as f32).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let progress = 0.08 + frac * 0.60;
            self.emit_export_progress(ExportProgress {
                export_id,
                session_id: session_id.to_string(),
                format,
                phase: "capturing".to_string(),
                progress,
                completed_frames: Some(completed),
                total_frames: Some(total),
                filename: None,
                path: None,
                bytes: None,
                message: format!("Capturing frame {completed} / {total}…"),
            });
        }
    }

    /// Broadcast an [`ExportProgress`] update over the session event stream (WS + SSE).
    pub fn emit_export_progress(&self, prog: ExportProgress) {
        let rev = self
            .sessions
            .read()
            .get(&prog.session_id)
            .map(|s| s.rev)
            .unwrap_or(0);
        let payload = serde_json::to_value(&prog).unwrap_or_else(|_| json!({}));
        self.emit(&prog.session_id, "export_progress", rev, payload);
    }

    /// Unified multi-format export pipeline (`.dotwork`, Portable `.html`, `.png`, `.svg` Glyph,
    /// looping `.gif`, `.mov`, `.mp4`, and Sprite Sheet) built over `dotwork-export` + `FrameRenderer`.
    pub async fn export_media(
        &self,
        session_id: &str,
        req: ExportRequest,
    ) -> Result<ExportArtifact, String> {
        self.export_media_with_id(session_id, req, None).await
    }

    /// Unified export pipeline with an explicit `export_id` so UI hosts receive live non-blocking
    /// `export_progress` events through `<DotworkStudio onExportProgress={...} />`.
    pub async fn export_media_with_id(
        &self,
        session_id: &str,
        req: ExportRequest,
        export_id: Option<&str>,
    ) -> Result<ExportArtifact, String> {
        let (title, stem, bundle_json, cached_preview) = {
            let guard = self.sessions.read();
            let s = guard
                .get(session_id)
                .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
            let design = req
                .design_id
                .as_deref()
                .filter(|id| !id.is_empty())
                .and_then(|id| s.designs.iter().find(|d| d.id == id))
                .or_else(|| s.active_design());
            let stem = design
                .map(|d| d.id.clone())
                .filter(|id| !id.is_empty())
                .unwrap_or_else(|| slug_stem(&s.title));
            let bundle_json = design.map(|d| d.bundle_json.clone()).unwrap_or_default();
            (s.title.clone(), stem, bundle_json, s.preview_png())
        };

        let ext = req.format.extension();
        let filename = match req.format {
            ExportFormat::SpriteSheet => format!("{stem}-sprite.png"),
            ExportFormat::SvgGlyph => format!("{stem}-glyph.svg"),
            _ => format!("{stem}.{ext}"),
        };

        let eid = export_id
            .map(str::to_string)
            .unwrap_or_else(|| format!("exp-{}", self.next_seq.fetch_add(1, Ordering::Relaxed)));
        struct ActiveExportGuard<'a> {
            exports: &'a Mutex<HashMap<String, (String, ExportFormat)>>,
            session_id: String,
        }
        impl Drop for ActiveExportGuard<'_> {
            fn drop(&mut self) {
                self.exports.lock().remove(&self.session_id);
            }
        }
        {
            self.active_exports
                .lock()
                .insert(session_id.to_string(), (eid.clone(), req.format));
        }
        let _active_export_guard = ActiveExportGuard {
            exports: &self.active_exports,
            session_id: session_id.to_string(),
        };
        self.emit_export_progress(ExportProgress {
            export_id: eid.clone(),
            session_id: session_id.to_string(),
            format: req.format,
            phase: "preparing".to_string(),
            progress: 0.04,
            completed_frames: None,
            total_frames: None,
            filename: Some(filename.clone()),
            path: None,
            bytes: None,
            message: format!("Preparing {} export…", ext.to_uppercase()),
        });

        let result: Result<ExportArtifact, String> = async {
            match req.format {
                ExportFormat::Dotwork => {
                let exp = self.export_dotwork(session_id, req.design_id.as_deref(), None)?;
                Ok(ExportArtifact {
                    filename: exp.filename,
                    mime_type: req.format.mime_type().to_string(),
                    format: req.format,
                    bytes: exp.bytes,
                    frame_count: 1,
                    width: None,
                    height: None,
                    loop_mode: LoopMode::None,
                })
            }
            ExportFormat::Paperclip => {
                let pc_source = self.export_paperclip_source(session_id, req.design_id.as_deref())?;
                Ok(ExportArtifact {
                    filename: filename.clone(),
                    mime_type: req.format.mime_type().to_string(),
                    format: req.format,
                    bytes: pc_source.into_bytes(),
                    frame_count: 1,
                    width: None,
                    height: None,
                    loop_mode: LoopMode::None,
                })
            }
            ExportFormat::PortableHtml => {
                self.emit_export_progress(ExportProgress {
                    export_id: eid.clone(),
                    session_id: session_id.to_string(),
                    format: req.format,
                    phase: "capturing".to_string(),
                    progress: 0.35,
                    completed_frames: None,
                    total_frames: None,
                    filename: Some(filename.clone()),
                    path: None,
                    bytes: None,
                    message: "Capturing preview frame…".to_string(),
                });
                let latest_png = match self
                    .capture_visual(
                        session_id,
                        &CapturePlan::Single {
                            at_secs: None,
                            preview_patch: None,
                            pc_overrides: BTreeMap::new(),
                        },
                    )
                    .await
                {
                    Ok(cap) => cap.contact_sheet_png.or(cached_preview),
                    Err(_) => cached_preview,
                };
                let effective_bundle = if !bundle_json.is_empty() {
                    bundle_json
                } else {
                    self.export_dotwork(session_id, req.design_id.as_deref(), None)
                        .ok()
                        .and_then(|e| {
                            if e.bytes.starts_with(b"PK\x03\x04") {
                                dotwork_compiler::export::PackedBundle::from_zip(
                                    &e.bytes,
                                    dotwork_compiler::export::ReadLimits::default(),
                                )
                                    .ok()
                                    .and_then(|p| p.to_json().ok())
                            } else {
                                String::from_utf8(e.bytes).ok()
                            }
                        })
                        .unwrap_or_else(|| "{}".to_string())
                };
                self.emit_export_progress(ExportProgress {
                    export_id: eid.clone(),
                    session_id: session_id.to_string(),
                    format: req.format,
                    phase: "encoding".to_string(),
                    progress: 0.78,
                    completed_frames: None,
                    total_frames: None,
                    filename: Some(filename.clone()),
                    path: None,
                    bytes: None,
                    message: "Packing offline Portable HTML…".to_string(),
                });
                let include_controls = req.include_controls;
                let title_owned = title.clone();
                let bytes = tokio::task::spawn_blocking(move || {
                    encode_portable_html(
                        &title_owned,
                        &effective_bundle,
                        latest_png.as_deref(),
                        include_controls,
                    )
                })
                .await
                .map_err(|e| e.to_string())??;
                Ok(ExportArtifact {
                    filename,
                    mime_type: req.format.mime_type().to_string(),
                    format: req.format,
                    bytes,
                    frame_count: 1,
                    width: None,
                    height: None,
                    loop_mode: LoopMode::None,
                })
            }
            ExportFormat::Png => {
                self.emit_export_progress(ExportProgress {
                    export_id: eid.clone(),
                    session_id: session_id.to_string(),
                    format: req.format,
                    phase: "capturing".to_string(),
                    progress: 0.45,
                    completed_frames: Some(0),
                    total_frames: Some(1),
                    filename: Some(filename.clone()),
                    path: None,
                    bytes: None,
                    message: "Capturing canvas PNG…".to_string(),
                });
                let cap = self
                    .capture_visual(
                        session_id,
                        &CapturePlan::Single {
                            at_secs: None,
                            preview_patch: None,
                            pc_overrides: BTreeMap::new(),
                        },
                    )
                    .await?;
                let bytes = cap
                    .contact_sheet_png
                    .ok_or_else(|| "No PNG frame captured.".to_string())?;
                let (w, h) = image::load_from_memory(&bytes)
                    .map(|img| (Some(img.width()), Some(img.height())))
                    .unwrap_or((None, None));
                Ok(ExportArtifact {
                    filename,
                    mime_type: req.format.mime_type().to_string(),
                    format: req.format,
                    bytes,
                    frame_count: 1,
                    width: w,
                    height: h,
                    loop_mode: LoopMode::None,
                })
            }
            ExportFormat::SvgGlyph => {
                self.emit_export_progress(ExportProgress {
                    export_id: eid.clone(),
                    session_id: session_id.to_string(),
                    format: req.format,
                    phase: "capturing".to_string(),
                    progress: 0.35,
                    completed_frames: Some(0),
                    total_frames: Some(1),
                    filename: Some(filename.clone()),
                    path: None,
                    bytes: None,
                    message: "Capturing silhouette…".to_string(),
                });
                let cap = self
                    .capture_visual(
                        session_id,
                        &CapturePlan::Single {
                            at_secs: None,
                            preview_patch: None,
                            pc_overrides: BTreeMap::new(),
                        },
                    )
                    .await?;
                let png = cap
                    .contact_sheet_png
                    .ok_or_else(|| "No frame captured for SVG glyph.".to_string())?;
                self.emit_export_progress(ExportProgress {
                    export_id: eid.clone(),
                    session_id: session_id.to_string(),
                    format: req.format,
                    phase: "encoding".to_string(),
                    progress: 0.72,
                    completed_frames: Some(1),
                    total_frames: Some(1),
                    filename: Some(filename.clone()),
                    path: None,
                    bytes: None,
                    message: "Tracing SVG glyph…".to_string(),
                });
                let threshold = req.glyph_threshold.unwrap_or(0.45);
                let (bytes, w, h) =
                    tokio::task::spawn_blocking(move || encode_svg_glyph(&png, threshold))
                        .await
                        .map_err(|e| e.to_string())??;
                Ok(ExportArtifact {
                    filename,
                    mime_type: req.format.mime_type().to_string(),
                    format: req.format,
                    bytes,
                    frame_count: 1,
                    width: Some(w),
                    height: Some(h),
                    loop_mode: LoopMode::None,
                })
            }
            ExportFormat::Gif | ExportFormat::Mov | ExportFormat::Mp4 | ExportFormat::SpriteSheet => {
                let sampled = build_timeline_plan(&req.timeline);
                let total_samples = match &sampled.plan {
                    CapturePlan::Filmstrip { times, .. } => times.len(),
                    _ => 1,
                };
                self.emit_export_progress(ExportProgress {
                    export_id: eid.clone(),
                    session_id: session_id.to_string(),
                    format: req.format,
                    phase: "capturing".to_string(),
                    progress: 0.08,
                    completed_frames: Some(0),
                    total_frames: Some(total_samples),
                    filename: Some(filename.clone()),
                    path: None,
                    bytes: None,
                    message: format!("Capturing 0 / {total_samples} frames…"),
                });
                let cap = self.capture_visual(session_id, &sampled.plan).await?;
                let default_cap_w = match req.format {
                    ExportFormat::Gif => Some(640),
                    ExportFormat::SpriteSheet => Some(280),
                    _ => None,
                };
                let max_w = req.max_width.or(default_cap_w);
                self.emit_export_progress(ExportProgress {
                    export_id: eid.clone(),
                    session_id: session_id.to_string(),
                    format: req.format,
                    phase: "encoding".to_string(),
                    progress: 0.74,
                    completed_frames: Some(total_samples),
                    total_frames: Some(total_samples),
                    filename: Some(filename.clone()),
                    path: None,
                    bytes: None,
                    message: format!("Encoding {}…", ext.to_uppercase()),
                });
                let format = req.format;
                let fps = sampled.fps;
                let loop_mode = sampled.loop_mode;
                let (bytes, out_w, out_h, frame_count) = tokio::task::spawn_blocking(move || {
                    let frames = finalize_loop_frames(&cap.frames, &sampled, max_w)?;
                    let count = frames.len();
                    let w = frames.first().map(|f| f.width());
                    let h = frames.first().map(|f| f.height());
                    let (b, ow, oh) = match format {
                        ExportFormat::Gif => encode_gif(&frames, fps).map(|b| (b, w, h))?,
                        ExportFormat::Mov | ExportFormat::Mp4 => {
                            encode_video(&frames, fps, format).map(|b| (b, w, h))?
                        }
                        ExportFormat::SpriteSheet => {
                            encode_sprite_sheet(&frames, max_w.unwrap_or(280))
                                .map(|(b, sw, sh)| (b, Some(sw), Some(sh)))?
                        }
                        _ => unreachable!(),
                    };
                    Ok::<_, String>((b, ow, oh, count))
                })
                .await
                .map_err(|e| e.to_string())??;

                Ok(ExportArtifact {
                    filename,
                    mime_type: req.format.mime_type().to_string(),
                    format: req.format,
                    bytes,
                    frame_count,
                    width: out_w,
                    height: out_h,
                    loop_mode,
                })
            }
            }
        }
        .await;

        drop(_active_export_guard);

        if let Err(ref err) = result {
            self.emit_export_progress(ExportProgress {
                export_id: eid,
                session_id: session_id.to_string(),
                format: req.format,
                phase: "error".to_string(),
                progress: 1.0,
                completed_frames: None,
                total_frames: None,
                filename: None,
                path: None,
                bytes: None,
                message: err.clone(),
            });
        }
        result
    }

    /// Assemble the live session into an in-memory [`DotprojArchive`] without ZIP encoding.
    /// Used directly by directory-backed `.dotproj` saves to avoid a ZIP compress+decompress round-trip.
    pub fn build_dotproj_archive(
        &self,
        session_id: &str,
        preview_png: Option<Vec<u8>>,
    ) -> Result<DotprojArchive, String> {
        let session = {
            let guard = self.sessions.read();
            guard
                .get(session_id)
                .cloned()
                .ok_or_else(|| format!("Session \"{session_id}\" not found."))?
        };
        let mut archive = DotprojArchive::new(&session.id, &session.title);
        archive.manifest.engine = session.engine.clone();
        archive.manifest.render_module_id = session.render_module_id.clone();
        archive.preview_png = preview_png.or_else(|| session.preview_png());
        archive.assets = session.workspace.bytes_map_under("assets/");
        archive.manifest.sources = session.sources.clone();
        archive.sources_files = session.workspace.bytes_map_under("sources/");
        archive.manifest.pc_entries = session.pc_entries.clone();
        archive.pc_files = session.workspace.text_map_under("pc/");
        archive.code_files = session.workspace.text_map_under("code/");
        archive.engine_files = session.workspace.text_map_under("engines/");
        archive.manifest.conversations = session.conversations.keys().cloned().collect();
        archive.manifest.fonts = session.project_fonts.clone();
        archive.manifest.global_styles = session.project_global_styles.clone();
        archive.manifest.assets = session.project_assets_policy.clone();
        archive.manifest.targets = session.project_targets.clone();
        archive.conversation_logs = session.conversations.clone();
        archive.room_threads_json = session
            .room
            .encode_threads_json()
            .ok()
            .and_then(|b| String::from_utf8(b).ok());
        archive.room_messages_jsonl = session
            .room
            .encode_messages_jsonl()
            .ok()
            .and_then(|b| String::from_utf8(b).ok());
        archive.room_doodle_json = if session.doodle.is_empty() {
            None
        } else {
            session.doodle.encode_json().ok()
        };
        archive.manifest.active_design_id = if session.active_design_id.is_empty() {
            None
        } else {
            Some(session.active_design_id.clone())
        };
        for design in &session.designs {
            let exported = self.export_dotwork(session_id, Some(&design.id), None)?;
            archive.add_design(
                &design.id,
                &design.name,
                exported.bytes,
                Some(exported.skin_hash),
            );
        }
        Ok(archive)
    }

    /// Pack the entire session into a `.dotproj` ZIP archive (ready to write to disk by Desktop host).
    pub fn export_dotproj(&self, session_id: &str, preview_png: Option<Vec<u8>>) -> Result<Vec<u8>, String> {
        self.build_dotproj_archive(session_id, preview_png)?.to_bytes()
    }

}

/// What a Brushwork `.dotwork` export reads from a session while its lock is held.
struct BrushworkExportSource {
    title: String,
    /// The hydrated Book: lowered from the live `.pc` when it lowers, else `assets/book.json`.
    book: Value,
    /// Backplate image bytes from the workspace, by the exact ref the Book names them with.
    images: BTreeMap<String, Vec<u8>>,
    poster_png: Option<Vec<u8>>,
}

/// The Brushwork export source for a session, or `None` when the session isn't Brushwork (or has
/// no Book at all), so the design export runs as before.
fn brushwork_export_source(
    s: &Session,
    allowed_roots: &[PathBuf],
) -> Result<Option<BrushworkExportSource>, String> {
    let mut entries: Vec<&PcEntrypoint> = s
        .pc_entries
        .iter()
        .filter(|e| crate::engine_policy::is_brushwork_target(&e.target))
        .collect();
    entries.sort_by_key(|e| !e.active);
    let is_brushwork = matches!(s.engine.as_deref(), Some("particle" | "brushwork"))
        || (s.render_module_id.is_none()
            && s.designs.is_empty()
            && (!entries.is_empty() || s.workspace.exists("assets/book.json")));
    if !is_brushwork {
        return Ok(None);
    }
    let lowered = lower_workspace_book(s, &entries, allowed_roots)?;
    let from_pc = lowered.is_some();
    let mut book = match lowered {
        Some(book) => book,
        None => match s.workspace.read_bytes("assets/book.json") {
            Some(bytes) => serde_json::from_slice::<Value>(&bytes)
                .map_err(|e| format!("Invalid Brushwork book.json: {e}"))?,
            None => return Ok(None),
        },
    };
    crate::brushwork_assets::hydrate(&mut book, &s.workspace);
    let mut images = BTreeMap::new();
    for plate in book.get("backplates").and_then(Value::as_array).into_iter().flatten() {
        let Some(raw) = backplate_ref(plate) else { continue };
        if images.contains_key(raw) || is_external_ref(raw) {
            continue;
        }
        let bytes = workspace_asset_path(raw).and_then(|p| s.workspace.read_bytes(&p).map(|b| (p, b.to_vec())));
        match bytes {
            Some((_, bytes)) if !from_pc || image_mime(&bytes).is_some() => {
                images.insert(raw.to_string(), bytes);
            }
            // A Book fresh from the `.pc` must not ship a relative ref the player can't resolve.
            Some((path, _)) => {
                return Err(format!(
                    "Brushwork export: backplate image `{path}` is not a PNG, JPEG, WebP or GIF image."
                ))
            }
            None if from_pc => {
                return Err(format!(
                    "Brushwork export: backplate image `{raw}` is missing from the workspace assets."
                ))
            }
            None => {}
        }
    }
    Ok(Some(BrushworkExportSource {
        title: s.title.clone(),
        book,
        images,
        poster_png: s.workspace.read_bytes("preview.png").map(|b| b.to_vec()),
    }))
}

/// The Book of the first Brushwork `.pc` entry (active first) that renders one, so an export never
/// ships a stale `assets/book.json` when the source it came from is right there. `Ok(None)` when
/// no entry renders a `Book` (no `.pc`, or component libraries only). An active entry that fails to
/// load, or whose `Book` fails to lower or has no scenes, is an error rather than a silent fallback
/// to a different Book.
fn lower_workspace_book(
    s: &Session,
    entries: &[&PcEntrypoint],
    allowed_roots: &[PathBuf],
) -> Result<Option<Value>, String> {
    if entries.is_empty() {
        return Ok(None);
    }
    let pc_files = s.effective_pc_files();
    let loader = super::pc_live::SessionPcLoader::for_session(s, &pc_files, allowed_roots.to_vec());
    for entry in entries {
        let lowered = paperclip::PcGraph::load(&entry.path, &loader).and_then(|graph| {
            let renders_book = graph
                .entry_doc()?
                .components
                .iter()
                .any(|c| c.render.as_ref().is_some_and(|r| r.tag == "Book"));
            if !renders_book {
                return Ok(None);
            }
            let book = dotwork_paperclip::lower_book(&graph, None)?;
            if book.scenes.is_empty() {
                return Err("its Book has no scenes".to_string());
            }
            serde_json::to_value(&book).map(Some).map_err(|e| e.to_string())
        });
        match lowered {
            Ok(Some(book)) => return Ok(Some(book)),
            Err(e) if entry.active => {
                return Err(format!("Brushwork export: `pc/{}` can't be exported: {e}", entry.path))
            }
            Ok(None) | Err(_) => {}
        }
    }
    Ok(None)
}

/// The image a backplate names, as the web player reads it: `asset`, else `imageUrl`.
fn backplate_ref(plate: &Value) -> Option<&str> {
    plate
        .get("asset")
        .and_then(Value::as_str)
        .or_else(|| plate.get("imageUrl").and_then(Value::as_str))
        .filter(|r| !r.trim().is_empty())
}

/// The workspace path (`assets/...`) a backplate ref names; `None` for remote, inline, route or
/// escaping refs, which are left as they are.
fn workspace_asset_path(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if is_external_ref(trimmed) {
        return None;
    }
    let rel = trimmed.trim_start_matches("./").trim_start_matches('/');
    if rel.split('/').any(|part| part.is_empty() || part == "." || part == "..") {
        return None;
    }
    Some(if rel.starts_with("assets/") { rel.to_string() } else { format!("assets/{rel}") })
}

/// A remote, inline or server-route ref the export leaves as it is.
fn is_external_ref(raw: &str) -> bool {
    let trimmed = raw.trim();
    trimmed.contains("://") || trimmed.starts_with("data:") || trimmed.starts_with("blob:") || trimmed.starts_with("/api/")
}

/// The media type of image bytes a `.dotwork` may carry.
fn image_mime(bytes: &[u8]) -> Option<&'static str> {
    match image::guess_format(bytes).ok()? {
        image::ImageFormat::Png => Some("image/png"),
        image::ImageFormat::Jpeg => Some("image/jpeg"),
        image::ImageFormat::WebP => Some("image/webp"),
        image::ImageFormat::Gif => Some("image/gif"),
        _ => None,
    }
}

/// Pack a Brushwork `book.json` into the canonical `runtimeClass: "brushwork"` `.dotwork`
/// ([`dotwork_compiler::export::bundle_for_book`]: the Book at `skin.book`, its `interface`, and the
/// `portableGpu` payload), with an optional poster and `behavior.js`.
pub fn pack_brushwork_dotwork(
    title: &str,
    book_bytes: &[u8],
    poster_png: Option<&[u8]>,
    behavior_js: Option<&str>,
) -> Result<ExportedDotwork, String> {
    let book: Value = serde_json::from_slice(book_bytes)
        .map_err(|e| format!("Invalid Brushwork book.json: {e}"))?;
    pack_brushwork_book(title, book, &BTreeMap::new(), poster_png, behavior_js, None)
}

/// [`pack_brushwork_dotwork`] for a parsed Book, baking each backplate image in `images` (keyed by
/// the ref the Book names it with) as a bundle asset and pointing that backplate's `asset` and
/// `imageUrl` at the asset key. Only the exported copy is rewritten.
pub(super) fn pack_brushwork_book(
    title: &str,
    book: Value,
    images: &BTreeMap<String, Vec<u8>>,
    poster_png: Option<&[u8]>,
    behavior_js: Option<&str>,
    platforms: Option<Vec<dotwork_runtime::schema::Platform>>,
) -> Result<ExportedDotwork, String> {
    let resolved_title = book
        .get("title")
        .or_else(|| book.get("name"))
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(title)
        .to_string();
    let typed: dotwork_brushwork::BookDocument =
        serde_json::from_value(book).map_err(|e| format!("Invalid Brushwork book.json: {e}"))?;
    let slug: String = resolved_title
        .to_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect::<String>()
        .trim_matches('-')
        .to_string();
    let slug = if slug.is_empty() { "brushwork".to_string() } else { slug };
    let options = BuildOptions {
        platforms: platforms.unwrap_or_default(),
        ..BuildOptions::default()
    };
    let mut packed = dotwork_compiler::export::bundle_for_book(&typed, &slug, &options)
        .map_err(|e| format!("pack Brushwork .dotwork: {e}"))?;
    if typed.name.is_none() {
        packed
            .bundle
            .skin
            .document
            .unknown
            .insert("name".to_string(), Value::String(resolved_title.clone()));
    }

    let mut keys: BTreeMap<&str, String> = BTreeMap::new();
    for (raw, bytes) in images {
        if let Some(mime) = image_mime(bytes) {
            keys.insert(raw.as_str(), packed.add_asset(mime, bytes.clone(), None, None));
        }
    }
    if let Some(plates) = packed
        .bundle
        .skin
        .book
        .as_mut()
        .and_then(|b| b.get_mut("backplates"))
        .and_then(Value::as_array_mut)
    {
        for plate in plates.iter_mut() {
            let Some(key) = backplate_ref(plate).and_then(|raw| keys.get(raw)).cloned() else { continue };
            if let Some(obj) = plate.as_object_mut() {
                obj.insert("asset".to_string(), Value::String(key.clone()));
                obj.insert("imageUrl".to_string(), Value::String(key));
            }
        }
    }
    if let Some((poster, mime)) = poster_png.and_then(|p| image_mime(p).map(|m| (p, m))) {
        let key = packed.add_asset(mime, poster.to_vec(), None, None);
        packed.bundle.baked.poster = Some(key);
    }
    if let Some(js) = behavior_js {
        packed.add_script(
            dotwork_runtime::schema::ScriptRole::Behavior,
            dotwork_compiler::export::container::BEHAVIOR_ENTRY,
            js,
            None,
        );
    }
    packed.rehash_skin();

    let bytes = packed.to_zip().map_err(|e| format!("pack Brushwork .dotwork: {e}"))?;
    Ok(ExportedDotwork {
        filename: format!("{slug}.dotwork"),
        skin_hash: packed.bundle.skin_hash.clone(),
        bytes,
    })
}

