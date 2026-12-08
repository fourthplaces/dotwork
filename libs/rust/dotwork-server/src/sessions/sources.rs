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
            ingested.push(ingest::ingest_attachment(inp)?);
        }

        let (added_items, suggestions, rev, snap) = {
            let mut guard = self.sessions.write().expect("session lock");
            let s = guard
                .get_mut(session_id)
                .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
            if replace {
                s.sources.clear();
                s.workspace.clear_sources();
            }
            let mut added = Vec::new();
            let mut tx = WorkspaceTransaction::new(author, "user", "Attach sources");
            tx.record_history = false;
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
                if s.preview_png().is_none() {
                    if let Some(prev) = item.preview_png {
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
            let commit = s.workspace.commit(tx)?;
            s.rev = commit.rev;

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

            (added, suggestions, s.rev, s.snapshot_json())
        };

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
            let mut guard = self.sessions.write().expect("session lock");
            let s = guard
                .get_mut(session_id)
                .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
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
        let guard = self.sessions.read().expect("session lock");
        let s = guard
            .get(session_id)
            .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
        let clean = rel_path.trim_start_matches('/').trim_start_matches("sources/");
        Ok(s.workspace
            .read_bytes(&format!("sources/{clean}"))
            .map(|b| b.to_vec()))
    }

    /// Return all ingested sources, style suggestions, and embedded/derived file bytes.
    pub fn list_sources(&self, session_id: &str) -> Result<ProjectSourcesListing, String> {
        let guard = self.sessions.read().expect("session lock");
        let s = guard
            .get(session_id)
            .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
        let suggestions = ingest::suggest_styles_for_sources(&s.sources);
        Ok(ProjectSourcesListing {
            sources: s.sources.clone(),
            suggestions,
            files: s.workspace.bytes_map_under("sources/"),
        })
    }

    /// List all documents currently stored in the session's unified [`WorkspaceDocumentStore`].
    pub fn list_workspace_docs(&self, session_id: &str) -> Result<Vec<WorkspaceDocListing>, String> {
        let guard = self.sessions.read().expect("session lock");
        let s = guard
            .get(session_id)
            .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
        Ok(s.workspace.list_all())
    }

    /// Read any document (text or binary) from the session's unified [`WorkspaceDocumentStore`].
    pub fn read_workspace_doc(
        &self,
        session_id: &str,
        path: &str,
    ) -> Result<Option<(DocRef, Vec<u8>)>, String> {
        let guard = self.sessions.read().expect("session lock");
        let s = guard
            .get(session_id)
            .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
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
        let (commit, report, snap) = {
            let mut guard = self.sessions.write().expect("session lock");
            let s = guard
                .get_mut(session_id)
                .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
            let commit = s.workspace.commit(tx)?;
            s.rev = commit.rev;
            let report = s.run_reactors(
                &self.reactors,
                &commit.changed_paths,
                WorkspaceChangeReason::Commit,
            );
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
        let (title, sources, sources_files, rev_now) = {
            let guard = self.sessions.read().expect("session lock");
            let s = guard
                .get(session_id)
                .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
            (
                s.title.clone(),
                s.sources.clone(),
                s.workspace.bytes_map_under("sources/"),
                s.rev,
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
    ) -> Result<(SynthesizedOutput, Value, String), String> {
        let (rev, snap, checkpoint_id, reactor_events) = {
            let mut guard = self.sessions.write().expect("session lock");
            let s = guard
                .get_mut(session_id)
                .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;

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

            tx.next_meta = Some(s.capture_meta());
            let commit = s.workspace.commit(tx)?;
            s.rev = commit.rev;
            let report = s.run_reactors(
                &self.reactors,
                &commit.changed_paths,
                WorkspaceChangeReason::Commit,
            );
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

            if !synth.staged_variations.is_empty() {
                s.staging = StagingSet {
                    proposals: synth.staged_variations.clone(),
                    previewing_id: None,
                };
            } else {
                s.staging.proposals.clear();
                s.staging.previewing_id = None;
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

}
