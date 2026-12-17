use super::*;

impl SessionStore {
    /// One-shot cold-start agent briefing combining live Studio focus (`perf`, `rects`,
    /// `runtimeErrors`, `lockedParams`, `pin`, `gesturePath`), a focused `#source_id`-annotated
    /// Paperclip AST outline, visible tokens & reusable public components, code files, and
    /// staging state in a single round-trip.
    pub fn brief_session(
        &self,
        session_id: &str,
        focus_override: Option<&str>,
        max_chars: Option<usize>,
    ) -> Result<(Value, Option<Vec<u8>>), String> {
        let obs = self.observe(session_id)?;
        let meta_source_id = obs
            .focus
            .selected_layer_meta
            .as_ref()
            .and_then(|m| m.get("sourceId"))
            .and_then(Value::as_str)
            .map(str::to_string);
        let meta_owner_comp = obs
            .focus
            .selected_layer_meta
            .as_ref()
            .and_then(|m| m.get("ownerComponentName"))
            .and_then(Value::as_str)
            .map(str::to_string);
        let meta_source_file = obs
            .focus
            .selected_layer_meta
            .as_ref()
            .and_then(|m| m.get("sourceFile"))
            .and_then(Value::as_str)
            .map(str::to_string);
        let auto_focus = focus_override
            .map(str::to_string)
            .or(meta_source_id)
            .or_else(|| meta_owner_comp.clone())
            .or_else(|| obs.focus.selected_entity_id.clone())
            .or_else(|| obs.focus.selected_layer_name.clone());

        let outline = self
            .pc_outline(
                session_id,
                None,
                &paperclip::OutlineOptions {
                    focus: auto_focus.clone(),
                    ..paperclip::OutlineOptions::default()
                },
            )
            .ok();
        let cap = max_chars.unwrap_or(6_000);
        let mut outline_truncated = false;
        let mut outline_omitted_chars: usize = 0;
        let outline_text = outline.as_ref().map(|o| {
            let total = o.text.chars().count();
            if total > cap {
                outline_truncated = true;
                outline_omitted_chars = total.saturating_sub(cap);
                let mut s: String = o.text.chars().take(cap).collect();
                s.push_str(&format!(
                    "\n…[truncated: omitted {outline_omitted_chars} of {total} chars; pass focus=\"<name>\" to zoom]"
                ));
                s
            } else {
                o.text.clone()
            }
        });

        let iface = self.pc_interface(session_id, None).ok();
        let entry_file = iface.as_ref().map(|i| i.entry.clone()).unwrap_or_default();
        let mut tokens_by_category: BTreeMap<&'static str, Vec<Value>> = BTreeMap::new();
        let tokens_compact: Vec<Value> = iface
            .as_ref()
            .map(|i| {
                i.tokens
                    .iter()
                    .map(|t| {
                        let lower = t.name.to_ascii_lowercase();
                        let cat = if lower.contains("surface") || lower.contains("bg") || lower.contains("backdrop") {
                            "surface"
                        } else if lower.contains("ink") || lower.contains("text") || lower.contains("fg") || lower.contains("muted") {
                            "ink"
                        } else if lower.contains("border") || lower.contains("line") || lower.contains("divider") {
                            "border"
                        } else if lower.contains("accent") || lower.contains("primary") || lower.contains("blue") || lower.contains("green") || lower.contains("danger") || lower.contains("red") || lower.contains("purple") {
                            "accent"
                        } else if lower.contains("radius") || lower.contains("round") {
                            "radius"
                        } else if lower.contains("space") || lower.contains("gap") || lower.contains("pad") {
                            "space"
                        } else if lower.contains("font") || lower.contains("type") || lower.contains("size") {
                            "typography"
                        } else if lower.contains("ease") || lower.contains("spring") || lower.contains("duration") || lower.contains("motion") {
                            "motion"
                        } else {
                            "other"
                        };
                        let item = json!({
                            "name": t.name,
                            "type": t.type_name,
                            "value": t.value,
                        });
                        tokens_by_category.entry(cat).or_default().push(item.clone());
                        item
                    })
                    .collect()
            })
            .unwrap_or_default();

        let components_compact: Vec<Value> = iface
            .as_ref()
            .map(|i| {
                i.components
                    .iter()
                    .map(|c| {
                        let variant_names: Vec<String> = c
                            .variants
                            .iter()
                            .map(|v| match v {
                                paperclip::InferredVariant::Boolean { name, .. } => name.clone(),
                                paperclip::InferredVariant::Exclusive { group, states, .. } => {
                                    format!("{group}={}", states.join("|"))
                                }
                            })
                            .collect();
                        let slot_names: Vec<String> =
                            c.slots.iter().map(|s| s.name.clone()).collect();
                        let alias = c
                            .import_alias
                            .clone()
                            .or_else(|| {
                                if !c.file.is_empty() && c.file != entry_file {
                                    Path::new(&c.file)
                                        .file_stem()
                                        .and_then(OsStr::to_str)
                                        .map(|s| s.chars().take(1).collect::<String>())
                                } else {
                                    None
                                }
                            });
                        let import_snippet = if !c.file.is_empty() && c.file != entry_file {
                            let al = alias.as_deref().unwrap_or("ui");
                            Some(format!("import \"./{}\" as {al}", c.file))
                        } else {
                            None
                        };
                        json!({
                            "name": c.name,
                            "file": c.file,
                            "isPublic": c.is_public,
                            "importSnippet": import_snippet,
                            "rootTag": c.root_tag,
                            "rootSourceId": c.root_source_id,
                            "doc": c.doc_text,
                            "props": c.props.iter().map(|p| json!({
                                "name": p.name,
                                "type": p.inferred_type.as_type_name(),
                                "default": p.default_value,
                            })).collect::<Vec<_>>(),
                            "variants": variant_names,
                            "slots": slot_names,
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();

        let open_threads_compact: Vec<Value> = self
            .list_room_threads(session_id, Some(ThreadStatus::Open))
            .unwrap_or_default()
            .into_iter()
            .filter(|t| t.anchor.is_some())
            .map(|t| {
                let msgs = self
                    .list_room_messages(session_id, Some(&t.id))
                    .unwrap_or_default();
                let latest = msgs.last().map(|m| json!({
                    "id": m.id,
                    "author": m.actor.name,
                    "text": truncate_label(&m.text, 160),
                    "atMs": m.at_ms,
                }));
                json!({
                    "id": t.id,
                    "version": t.version,
                    "anchor": t.anchor,
                    "activeClaim": t.active_claim,
                    "messageCount": msgs.len(),
                    "latest": latest,
                })
            })
            .collect();

        let code_files: Vec<String> = self
            .list_code_files(session_id)
            .map(|m| m.keys().cloned().collect())
            .unwrap_or_default();

        let pc_component_map = self
            .pc_index(session_id, None)
            .ok()
            .map(|idx| idx.component_map_text(Some(4_500)))
            .filter(|s| !s.is_empty());
        let live_screen_map = (!obs.focus.live_ui.is_empty())
            .then(|| paperclip::format_live_screen_map(&obs.focus.live_ui, Some(2_400)))
            .filter(|s| !s.is_empty());

        let mountable_components_compact: Vec<Value> = iface
            .as_ref()
            .map(|i| {
                i.mountable_components
                    .iter()
                    .map(|c| {
                        json!({
                            "name": c.name,
                            "file": c.file,
                            "target": c.target,
                            "importAlias": c.import_alias,
                            "suggestedImportPath": c.suggested_import_path,
                            "suggestedImportAlias": c.suggested_import_alias,
                            "doc": c.doc_text,
                            "props": c.props.iter().map(|p| json!({
                                "name": p.name,
                                "type": p.inferred_type.as_type_name(),
                                "default": p.default_value,
                            })).collect::<Vec<_>>(),
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();

        let registered_engines_compact: Vec<Value> = {
            let guard = self.sessions.read();
            let engine_files = guard
                .get(session_id)
                .map(|s| s.workspace.text_map_under("engines/"))
                .unwrap_or_default();
            let reg = session_engine_registry(&engine_files);
            let schemas = reg.schema_registry();
            reg.capabilities_list()
                .into_iter()
                .map(|cap| {
                    let is_mountable = cap.composition.as_ref().is_some_and(|c| c.mountable);
                    let is_specialized = cap.target_id.starts_with("custom/")
                        || cap.target_id.starts_with("dotwork/");
                    let (description, elements) = if is_mountable || is_specialized {
                        schemas
                            .get(&cap.target_id)
                            .map(|s| {
                                let els: Vec<String> = s
                                    .elements
                                    .iter()
                                    .take(10)
                                    .map(|el| {
                                        let args: Vec<String> = if !el.args.is_empty() {
                                            el.args
                                                .iter()
                                                .take(8)
                                                .map(|a| {
                                                    if !a.enum_values.is_empty() {
                                                        format!(
                                                            "{}: {}",
                                                            a.name,
                                                            a.enum_values.join("|")
                                                        )
                                                    } else {
                                                        a.name.clone()
                                                    }
                                                })
                                                .collect()
                                        } else {
                                            el.allowed_args.iter().take(8).cloned().collect()
                                        };
                                        if args.is_empty() {
                                            el.tag.clone()
                                        } else {
                                            format!("{}({})", el.tag, args.join(", "))
                                        }
                                    })
                                    .collect();
                                (s.description.clone(), els)
                            })
                            .unwrap_or_default()
                    } else {
                        (String::new(), Vec::new())
                    };
                    let mut entry = json!({
                        "targetId": cap.target_id,
                        "label": cap.label,
                        "categoryLabel": cap.category_label,
                        "supportsChildMounts": cap.supports_child_mounts,
                        "mountable": is_mountable,
                        "acceptsChildTargets": cap
                            .composition
                            .as_ref()
                            .map(|c| c.accepts_child_targets.clone())
                            .unwrap_or_default(),
                        "drillIn": cap.interaction.as_ref().is_some_and(|i| i.drill_in),
                    });
                    if !description.is_empty() {
                        entry["description"] = json!(description);
                    }
                    if !elements.is_empty() {
                        entry["elements"] = json!(elements);
                    }
                    entry
                })
                .collect()
        };

        let doodle_strokes: Vec<Value> = self
            .list_channel_doodle_strokes(session_id, None)
            .unwrap_or_default()
            .into_iter()
            .map(|s| s.to_ai_json())
            .collect();
        let pipelines = self
            .describe_session_pipelines(session_id)
            .ok()
            .and_then(|v| v.get("pipelines").cloned())
            .unwrap_or_else(|| json!([]));
        let parsed_pipelines: Vec<crate::synthesis::EnginePipelineSpec> =
            serde_json::from_value(pipelines.clone()).unwrap_or_default();
        let engine_catalog = crate::engine_catalog::build_unified_engine_catalog(&parsed_pipelines);

        // Pre-inline verbatim `.pc` source for the user's selected component (or concise active
        // file / tail at Document Scope) so the AI can edit in 1 shot without wasting read steps.
        let selected_file = meta_source_file
            .as_deref()
            .or(obs.focus.active_pc_path.as_deref())
            .or_else(|| (!entry_file.is_empty()).then_some(entry_file.as_str()));
        let selected_component_source: Value = match (selected_file, meta_owner_comp.as_deref()) {
            (Some(f), Some(comp)) if !comp.trim().is_empty() => self
                .pc_read_component(session_id, f, comp)
                .ok()
                .map(|slice| {
                    let capped = if slice.source.chars().count() > 4_800 {
                        let mut s: String = slice.source.chars().take(4_800).collect();
                        s.push_str("\n/* ...truncated; call dotwork_pc_read_component for full slice */");
                        s
                    } else {
                        slice.source
                    };
                    let numbered = crate::pc_stream_projector::format_numbered_pc_lines(
                        &capped,
                        slice.line_start,
                    );
                    json!({
                        "file": slice.file,
                        "component": slice.component,
                        "lineStart": slice.line_start,
                        "lineEnd": slice.line_end,
                        "source": capped,
                        "numberedSource": numbered,
                        "referencedTokens": slice.referenced_tokens,
                    })
                })
                .unwrap_or(Value::Null),
            _ => Value::Null,
        };
        let (active_pc_source, active_pc_tail) = if selected_component_source.is_null() {
            if let Some(f) = selected_file {
                let clean = f.trim_start_matches('/').trim_start_matches("pc/");
                let full_key = format!("pc/{clean}");
                match self.read_workspace_doc(session_id, &full_key) {
                    Ok(Some((_, bytes))) => match String::from_utf8(bytes) {
                        Ok(txt) if txt.chars().count() <= 6_500 => {
                            let numbered =
                                crate::pc_stream_projector::format_numbered_pc_lines(&txt, 1);
                            (
                                json!({
                                    "file": clean,
                                    "source": txt,
                                    "numberedSource": numbered,
                                    "complete": true
                                }),
                                Value::Null,
                            )
                        }
                        Ok(txt) => {
                            let lines: Vec<&str> = txt.lines().collect();
                            let total_lines = lines.len();
                            let head_n = total_lines.min(28);
                            let head = lines[..head_n].join("\n");
                            let keep = total_lines.min(24);
                            let tail_start = total_lines.saturating_sub(keep);
                            let tail = lines[tail_start..].join("\n");
                            (
                                Value::Null,
                                json!({
                                    "file": clean,
                                    "head": head,
                                    "tail": tail,
                                    "tailStartLine": tail_start + 1,
                                    "totalLines": total_lines,
                                }),
                            )
                        }
                        Err(_) => (Value::Null, Value::Null),
                    },
                    _ => (Value::Null, Value::Null),
                }
            } else {
                (Value::Null, Value::Null)
            }
        } else {
            (Value::Null, Value::Null)
        };

        // When Batch/AI multi-selection spans multiple components, pre-inline up to 3 distinct
        // owning components (capped at 6,000 chars total) so 1-shot Fast Lane works across them!
        let mut selected_components_sources: Vec<Value> = Vec::new();
        if obs.focus.selected_nodes.len() > 1 {
            let mut seen_comp_keys: std::collections::BTreeSet<(String, String)> =
                std::collections::BTreeSet::new();
            let mut total_chars = 0usize;
            for node in &obs.focus.selected_nodes {
                let comp = node
                    .get("ownerComponentName")
                    .and_then(Value::as_str)
                    .or_else(|| {
                        (node.get("kind").and_then(Value::as_str) == Some("component"))
                            .then(|| node.get("name").and_then(Value::as_str))
                            .flatten()
                    });
                let file = node
                    .get("sourceFile")
                    .and_then(Value::as_str)
                    .or(selected_file);
                let (Some(f), Some(c)) = (file, comp) else {
                    continue;
                };
                let key = (f.to_string(), c.to_string());
                if !seen_comp_keys.insert(key) {
                    continue;
                }
                if selected_components_sources.len() >= 3 || total_chars >= 6_000 {
                    break;
                }
                if let Ok(slice) = self.pc_read_component(session_id, f, c) {
                    let budget = 6_000usize.saturating_sub(total_chars).min(3_200);
                    let capped = if slice.source.chars().count() > budget {
                        let mut s: String = slice.source.chars().take(budget).collect();
                        s.push_str("\n/* ...truncated */");
                        s
                    } else {
                        slice.source
                    };
                    total_chars += capped.chars().count();
                    let numbered = crate::pc_stream_projector::format_numbered_pc_lines(
                        &capped,
                        slice.line_start,
                    );
                    selected_components_sources.push(json!({
                        "file": slice.file,
                        "component": slice.component,
                        "lineStart": slice.line_start,
                        "lineEnd": slice.line_end,
                        "numberedSource": numbered,
                        "referencedTokens": slice.referenced_tokens,
                    }));
                }
            }
        }

        let pc_diagnostics: Vec<Value> = self
            .validate_pc_workspace(session_id, false)
            .ok()
            .and_then(|v| v.get("pcDiagnostics").and_then(Value::as_array).cloned())
            .unwrap_or_default()
            .into_iter()
            .take(20)
            .collect();

        // Summarize existing `@frame(...)` artboard rects + a guaranteed non-overlapping
        // `nextFrameOrigin` on the active `.pc` canvas so `@append` never guesses colliding coords.
        let (canvas_frames, next_frame_origin): (Vec<Value>, Value) = selected_file
            .and_then(|f| {
                let clean = f.trim_start_matches('/').trim_start_matches("pc/");
                let full_key = format!("pc/{clean}");
                let bytes = self.read_workspace_doc(session_id, &full_key).ok()??.1;
                let txt = String::from_utf8(bytes).ok()?;
                let doc = paperclip::parse_document(&txt, clean).ok()?;
                let frames = paperclip::collect_document_frames(&doc);
                if frames.is_empty() {
                    return None;
                }
                let gap = paperclip::infer_canvas_frame_gap(&frames);
                let (nx, ny) = paperclip::next_canvas_append_origin(&frames, gap);
                let compact: Vec<Value> = frames
                    .iter()
                    .take(24)
                    .map(|fr| {
                        json!({
                            "name": fr.name,
                            "x": fr.x,
                            "y": fr.y,
                            "width": fr.width,
                            "height": fr.height,
                        })
                    })
                    .collect();
                Some((
                    compact,
                    json!({
                        "file": clean,
                        "x": nx,
                        "y": ny,
                        "gap": gap,
                    }),
                ))
            })
            .unwrap_or_else(|| (Vec::new(), Value::Null));

        let brief = json!({
            "sessionId": session_id,
            "title": obs.snapshot.get("title").cloned().unwrap_or(Value::Null),
            "engine": obs.snapshot.get("engine").cloned().unwrap_or(Value::Null),
            "rev": obs.snapshot.get("rev").cloned().unwrap_or(Value::Null),
            "liveStudioAttached": obs.live_studio_attached,
            "focus": obs.focus,
            "autoFocusQuery": auto_focus,
            "selectedComponentSource": selected_component_source,
            "selectedComponentsSources": selected_components_sources,
            "activePcSource": active_pc_source,
            "activePcTail": active_pc_tail,
            "canvasFrames": canvas_frames,
            "nextFrameOrigin": next_frame_origin,
            "pcComponentMap": pc_component_map,
            "liveScreenMap": live_screen_map,
            "pcOutline": outline_text,
            "pcOutlineTruncated": outline_truncated,
            "pcOutlineOmittedChars": outline_omitted_chars,
            "pcEntry": iface.as_ref().map(|i| &i.entry),
            "target": iface.as_ref().map(|i| &i.target),
            "registeredEngines": registered_engines_compact,
            "engineCatalog": engine_catalog,
            "pipelines": pipelines,
            "doodleStrokes": doodle_strokes,
            "tokens": tokens_compact,
            "tokensByCategory": tokens_by_category,
            "components": components_compact,
            "mountableComponents": mountable_components_compact,
            "openThreadCount": open_threads_compact.len(),
            "openThreads": open_threads_compact,
            "pcDiagnostics": pc_diagnostics,
            "codeFiles": code_files,
            "staging": obs.staging,
            "canUndo": obs.snapshot.get("canUndo").cloned().unwrap_or(Value::Bool(false)),
            "canRedo": obs.snapshot.get("canRedo").cloned().unwrap_or(Value::Bool(false)),
        });
        Ok((brief, obs.preview_png))
    }

    /// Generate a style-matched illustration/asset via the configured image-gen provider,
    /// optionally run foreground cutout (`VisionOp::Cutout`), sample it into a Brushwork
    /// dot painting (`assets/paintings/gen.<slug>.json`), persist the PNG under
    /// `assets/generated/<slug>.png`, and optionally insert a reusable `public component`
    /// + live instance into the active Brushwork `.pc` scene as one atomic undoable tx.
    pub async fn paint_asset(
        &self,
        session_id: &str,
        req: PaintAssetRequest,
    ) -> Result<PaintAssetResult, String> {
        let slug: String = req
            .name
            .to_lowercase()
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
            .collect::<String>()
            .trim_matches('_')
            .to_string();
        let slug = if slug.is_empty() {
            "painted_asset".to_string()
        } else {
            slug
        };
        let pascal_name: String = slug
            .split('_')
            .filter(|p| !p.is_empty())
            .map(|p| {
                let mut ch = p.chars();
                match ch.next() {
                    Some(c) => format!("{}{}", c.to_ascii_uppercase(), ch.as_str()),
                    None => String::new(),
                }
            })
            .collect();
        let component_name = if pascal_name.is_empty() {
            "PaintedAsset".to_string()
        } else {
            pascal_name
        };

        // Gather style context (live canvas PNG + theme.pc color tokens) when `match_canvas_style` is true.
        let mut ref_images: Vec<crate::designer::VisionImageInput> = Vec::new();
        let mut style_hints: Vec<String> = Vec::new();
        if req.match_canvas_style {
            if let Ok(obs) = self.observe(session_id) {
                if let Some(png) = obs.preview_png {
                    ref_images.push(crate::designer::VisionImageInput {
                        mime_type: "image/png".to_string(),
                        data_base64: B64.encode(&png),
                    });
                }
            }
            if let Ok(iface) = self.pc_interface(session_id, None) {
                let colors: Vec<String> = iface
                    .tokens
                    .iter()
                    .filter(|t| t.type_name == "color")
                    .filter_map(|t| t.value.as_str().map(str::to_string))
                    .take(8)
                    .collect();
                if !colors.is_empty() {
                    style_hints.push(format!("Match palette: {}.", colors.join(", ")));
                }
            }
        }

        let full_prompt = if style_hints.is_empty() {
            format!(
                "{}. Isolated single subject centered on a clean uniform background, rich painterly brushwork texture, no text or watermarks.",
                req.prompt.trim()
            )
        } else {
            format!(
                "{}. {} Match the visual medium and brushwork texture of the reference canvas. Isolated single subject centered on a clean uniform background, no text or watermarks.",
                req.prompt.trim(),
                style_hints.join(" ")
            )
        };

        let raw_png = self
            .designer
            .generate_image(&full_prompt, &ref_images)
            .await?;

        // Optional foreground cutout (falls back gracefully to raw_png if Vision provider is unavailable).
        let (final_png, cutout_applied) = if req.cutout {
            match self.vision.run(crate::vision::VisionOp::Cutout, &raw_png).await {
                Ok(vr) if vr.cutout_png.is_some() => (vr.cutout_png.unwrap(), true),
                _ => (raw_png.clone(), false),
            }
        } else {
            (raw_png.clone(), false)
        };

        let painting_key = format!("gen.{slug}");
        let asset_path = format!("assets/generated/{slug}.png");
        let painting_path = format!("assets/paintings/{painting_key}.json");
        let max_dots = req.max_dots.unwrap_or(3200).clamp(250, 24_000);
        let painting_val = ingest::image_to_brushwork_painting(&final_png, &painting_key, max_dots)?;
        let dot_count = painting_val
            .get("x")
            .and_then(Value::as_array)
            .map(Vec::len)
            .unwrap_or(0);
        let palette: Vec<String> = painting_val
            .get("palette")
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(Value::as_str)
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default();
        let painting_bytes = serde_json::to_vec(&painting_val)
            .map_err(|e| format!("serialize painting JSON: {e}"))?;

        let mut inserted_into_scene: Option<String> = None;
        let rev = {
            let mut guard = self.sessions.write();
            let s = guard
                .get_mut(session_id)
                .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
            let mut tx = WorkspaceTransaction::new(
                "agent",
                "ai",
                format!("Painted asset {component_name}"),
            );
            tx.ops.push(DocOp::PutBlob {
                path: asset_path.clone(),
                bytes: final_png.clone(),
                media_type: Some("image/png".to_string()),
                retention: Some(RetentionPolicy::Versioned),
            });
            tx.ops.push(DocOp::PutBlob {
                path: painting_path.clone(),
                bytes: painting_bytes,
                media_type: Some("application/json".to_string()),
                retention: Some(RetentionPolicy::Versioned),
            });

            // Also inject painting into `assets/book.json` if present so live Brushwork sees it immediately.
            if let Some(book_raw) = s.workspace.read_bytes("assets/book.json") {
                if let Ok(mut book_val) = serde_json::from_slice::<Value>(&book_raw) {
                    if let Some(obj) = book_val.as_object_mut() {
                        let paints = obj
                            .entry("paintings".to_string())
                            .or_insert_with(|| Value::Object(Map::new()));
                        if let Some(pmap) = paints.as_object_mut() {
                            pmap.insert(painting_key.clone(), painting_val.clone());
                        }
                        if let Ok(updated_book) = serde_json::to_vec(&book_val) {
                            tx.ops.push(DocOp::PutBlob {
                                path: "assets/book.json".to_string(),
                                bytes: updated_book,
                                media_type: Some("application/json".to_string()),
                                retention: Some(RetentionPolicy::Versioned),
                            });
                        }
                    }
                }
            }

            // Optionally define `public component <ComponentName>` & place it inside a Brushwork `.pc` Scene.
            if let Some(ref target_scene) = req.insert_into_scene {
                let pc_entry = s
                    .pc_entries
                    .iter()
                    .find(|e| e.target == "dotwork/brushwork")
                    .map(|e| e.path.clone());
                if let Some(rel_pc) = pc_entry {
                    let full_pc = format!("pc/{rel_pc}");
                    if let Some(src) = s.workspace.read_text(&full_pc) {
                        let mut updated = src.clone();
                        let comp_header = format!("component {component_name}");
                        if !updated.contains(&comp_header) {
                            let comp_def = format!(
                                "\npublic component {component_name} {{\n  render Entity(label: \"{label}\", dots: {dots}) {{\n    style {{\n      painting: asset(\"paintings/{pkey}.json\")\n    }}\n    Flow(kind: \"wander\", far: 0.012, duration: 4.5)\n  }}\n}}\n",
                                label = req.name.replace('"', ""),
                                dots = dot_count.max(600),
                                pkey = painting_key,
                            );
                            updated.push_str(&comp_def);
                        }
                        // Insert an instance into the requested (or first) `Scene` via AST mutation!
                        if let Ok(mut doc) = paperclip::parse_document(&updated, &rel_pc) {
                            let target_scene_id = doc
                                .components
                                .iter()
                                .filter_map(|c| c.render.as_ref())
                                .filter(|r| r.tag == "Book")
                                .flat_map(|book_el| book_el.children.iter())
                                .filter_map(|ch| match ch {
                                    paperclip::ChildNode::Element(el) if el.tag == "Scene" => Some(el),
                                    _ => None,
                                })
                                .find(|sc| {
                                    if target_scene == "active" || target_scene == "*" {
                                        return true;
                                    }
                                    let alias_match = sc
                                        .name
                                        .as_deref()
                                        .is_some_and(|n| n.eq_ignore_ascii_case(target_scene));
                                    let name_arg_match = sc
                                        .args
                                        .iter()
                                        .find(|(k, _)| k == "name")
                                        .and_then(|(_, v)| v.as_str_like())
                                        .is_some_and(|n| n.eq_ignore_ascii_case(target_scene));
                                    alias_match || name_arg_match
                                })
                                .map(|sc| sc.id.clone());

                            if let Some(scene_id) = target_scene_id {
                                let at = req.at.unwrap_or([0.0, 0.0]);
                                let size = req.size.unwrap_or(0.26);
                                let new_el = paperclip::ElementNode {
                                    id: String::new(),
                                    namespace: None,
                                    tag: component_name.clone(),
                                    name: Some(slug.clone()),
                                    extends: None,
                                    args: vec![
                                        (
                                            "at".to_string(),
                                            paperclip::Expr::List(vec![
                                                paperclip::Expr::Number(at[0]),
                                                paperclip::Expr::Number(at[1]),
                                            ]),
                                        ),
                                        ("size".to_string(), paperclip::Expr::Number(size)),
                                    ],
                                    styles: Vec::new(),
                                    signals: Vec::new(),
                                    overrides: Vec::new(),
                                    children: Vec::new(),
                                    doc: None,
                                    span: paperclip::Span::default(),
                                };
                                if paperclip::apply_mutation(
                                    &mut doc,
                                    &paperclip::MutationOp::InsertChildElement {
                                        parent_id: scene_id.clone(),
                                        index: None,
                                        element: Box::new(new_el),
                                    },
                                ) {
                                    updated = paperclip::serialize_document(&doc);
                                    inserted_into_scene = Some(scene_id);
                                }
                            }
                        }
                        tx.ops.push(DocOp::PutText {
                            path: full_pc,
                            content: updated,
                            media_type: Some("text/plain".to_string()),
                            retention: Some(RetentionPolicy::Versioned),
                        });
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
            (s.rev, s.snapshot_json(), report.events)
        };

        let (rev, snapshot, reactor_events) = rev;
        for ev in reactor_events {
            self.emit(session_id, &ev.event_type, rev, ev.payload);
        }
        self.emit(
            session_id,
            "session_updated",
            rev,
            json!({
                "origin": "agent",
                "command": "paint_asset",
                "snapshot": snapshot,
            }),
        );

        Ok(PaintAssetResult {
            asset_path,
            painting_key,
            painting_path,
            component_name,
            slug,
            dot_count,
            cutout_applied,
            palette,
            inserted_into_scene,
            rev,
            png_bytes: final_png,
        })
    }


    /// Inject a live steering message ("Send now") into a session's active designer turn
    /// AND persist it to the Room thread so external MCP agents (`room_wait`) also wake immediately.
    pub fn steer_designer_turn(
        &self,
        session_id: &str,
        text: String,
        thread_id: Option<&str>,
    ) -> Result<Value, String> {
        let clean = text.trim().to_string();
        if clean.is_empty() {
            return Err("Steering message cannot be empty.".to_string());
        }
        let target_thread = thread_id
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(MAIN_THREAD_ID);

        let posted = self.post_room_message(
            session_id,
            target_thread,
            Actor::new("human:designer", ParticipantKind::Human, "Designer"),
            clean.clone(),
            None,
            None,
            Vec::new(),
            Vec::new(),
        )?;

        let (steered_active_turn, active_turn_id) = {
            let guard = self.active_turns.lock();
            if let Some(handle) = guard.get(session_id) {
                let sent = handle.steer_tx.send(clean.clone()).is_ok();
                (sent, Some(handle.turn_id.clone()))
            } else {
                (false, None)
            }
        };

        let rev = self
            .sessions
            .read()
            .get(session_id)
            .map(|s| s.rev)
            .unwrap_or(0);
        self.emit(
            session_id,
            "agent_steered",
            rev,
            json!({
                "threadId": target_thread,
                "messageId": posted.id,
                "text": clean,
                "steeredActiveTurn": steered_active_turn,
                "activeTurnId": active_turn_id,
            }),
        );

        Ok(json!({
            "ok": true,
            "sessionId": session_id,
            "threadId": target_thread,
            "messageId": posted.id,
            "steeredActiveTurn": steered_active_turn,
            "activeTurnId": active_turn_id,
        }))
    }

    /// Cooperatively cancel any active built-in designer turn on `session_id`.
    /// Cancels LLM network waits immediately while never aborting mid-`reconcile_batch`.
    pub fn cancel_designer_turn(&self, session_id: &str) -> Result<Value, String> {
        let turn_id = {
            let guard = self.active_turns.lock();
            if let Some(handle) = guard.get(session_id) {
                handle.cancelled.store(true, Ordering::SeqCst);
                handle.cancel_notify.notify_waiters();
                Some(handle.turn_id.clone())
            } else {
                None
            }
        };
        let _ = self.cancel_shotgun(session_id, None, None);
        let rev = self
            .sessions
            .read()
            .get(session_id)
            .map(|s| s.rev)
            .unwrap_or(0);
        if let Some(ref tid) = turn_id {
            self.emit(
                session_id,
                "designer_turn_cancelled",
                rev,
                json!({ "turnId": tid }),
            );
        }
        Ok(json!({
            "ok": true,
            "sessionId": session_id,
            "cancelled": turn_id.is_some(),
            "turnId": turn_id,
        }))
    }

    pub async fn designer_turn(
        &self,
        session_id: &str,
        prompt: String,
        frames_base64: Vec<String>,
    ) -> Result<(DesignerTurnOutput, Value), String> {
        let (outcome, snap) = self
            .designer_turn_with_options(session_id, prompt, frames_base64, None, None, None)
            .await?;
        Ok((
            DesignerTurnOutput {
                provider: outcome.provider,
                model: outcome.model,
                reply: outcome.reply,
                patch: outcome.patch,
            },
            snap,
        ))
    }

    /// Unified Chat turn supporting BOTH:
    /// 1. Full re-render / direction change from the project's immutable `sources/` (across ANY
    ///    engine — Brushwork, HTML/React, WGSL Skin — with real engine-streamed progress & full
    ///    undoable checkpointing).
    /// 2. Conversational parameter/role/scene refinements on active GPU Skin designs.
    pub async fn designer_turn_with_options(
        &self,
        session_id: &str,
        prompt: String,
        frames_base64: Vec<String>,
        mode: Option<&str>,
        explicit_style_id: Option<&str>,
        thread_id: Option<&str>,
    ) -> Result<(ChatTurnOutcome, Value), String> {
        self.designer_turn_with_run_settings(
            session_id,
            prompt,
            frames_base64,
            mode,
            explicit_style_id,
            thread_id,
            None,
        )
        .await
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn designer_turn_with_run_settings(
        &self,
        session_id: &str,
        prompt: String,
        frames_base64: Vec<String>,
        mode: Option<&str>,
        explicit_style_id: Option<&str>,
        thread_id: Option<&str>,
        run_settings: Option<ChatRunSettings>,
    ) -> Result<(ChatTurnOutcome, Value), String> {
        let now = now_epoch_ms();
        let (
            has_design,
            has_pc_files,
            has_sources,
            has_illustrated_sketch,
            last_assistant_invited_style,
            current_engine,
            last_style,
            target_scope,
        ) = {
            let guard = self.sessions.read();
            let s = guard
                .get(session_id)
                .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
            let scope = s
                .focus
                .selected_layer_name
                .clone()
                .or_else(|| s.focus.active_state_label.clone())
                .or_else(|| s.active_design().map(|d| d.name.clone()))
                .or_else(|| Some(s.title.clone()));
            let has_ill = s
                .sources
                .iter()
                .any(|src| src.derived.iter().any(|d| d.kind == "illustration"));
            let invited = s
                .conversations
                .get("main")
                .and_then(|log| log.iter().rev().find(|m| m.role == "assistant"))
                .is_some_and(|m| !m.quick_replies.is_empty() || m.text.trim_end().ends_with('?'));
            (
                s.active_design().is_some(),
                !s.pc_entries.is_empty(),
                !s.sources.is_empty(),
                has_ill,
                invited,
                s.engine.clone(),
                s.last_style_id.clone(),
                scope,
            )
        };

        let explicit_resynth = mode == Some("resynthesize") || explicit_style_id.is_some();
        let is_pure_dial = prompt_is_pure_dial_tweak(&prompt);
        let sketch_style_reply = has_illustrated_sketch
            && !is_pure_dial
            && (last_assistant_invited_style || prompt_requests_illustration_refinement(&prompt));
        let wants_resynth = explicit_resynth
            || (has_sources && !is_pure_dial && prompt_requests_resynthesis(&prompt))
            || sketch_style_reply
            || (!has_design
                && !has_pc_files
                && last_style.is_none()
                && !is_pure_dial
                && (has_sources || prompt_mentions_target_style(&prompt).is_some()));

        let short_label = truncate_label(&prompt, 42);

        if wants_resynth {
            let resolved_style = explicit_style_id
                .map(str::to_string)
                .or_else(|| prompt_mentions_target_style(&prompt))
                .or(last_style)
                .unwrap_or_else(|| match current_engine.as_deref() {
                    Some("html") => "html-card".to_string(),
                    Some("render-module") => "skin-currents".to_string(),
                    _ if !has_sources => "brushwork-abstract".to_string(),
                    _ => "brushwork-painting".to_string(),
                });

            self.set_agent_activity(
                session_id,
                "agent:chat",
                "Chat Designer",
                ParticipantActivity {
                    status: ActivityStatus::Thinking,
                    label: Some(format!("Re-rendering: {short_label}")),
                    target_scope,
                },
                Some(90_000),
            );

            // Persist user's prompt first so conversation order is always User -> AI
            let user_msg_rev = self
                .sessions
                .read()
                .get(session_id)
                .map(|s| s.rev);
            let _ = self.append_conversation(
                session_id,
                "main",
                ConversationMessage {
                    id: format!("msg-u-{}", now_epoch_ms()),
                    at_ms: now_epoch_ms(),
                    role: "user".to_string(),
                    author: "designer".to_string(),
                    text: prompt.clone(),
                    source_ids: Vec::new(),
                    pc_files_touched: Vec::new(),
                    rev: user_msg_rev,
                    style_id: Some(resolved_style.clone()),
                    quick_replies: Vec::new(),
                },
            );

            let cp_label = if prompt.trim().is_empty() {
                format!("Re-rendered {}", friendly_style_label(&resolved_style))
            } else {
                format!("Chat: {}", truncate_label(&prompt, 36))
            };
            let res = self
                .synthesize_style_with_options_and_label(
                    session_id,
                    &resolved_style,
                    "ai",
                    Some(prompt.clone()),
                    Some(cp_label),
                )
                .await;
            self.remove_presence(session_id, "agent:chat");

            let (synth, snap, cp_id) = res?;
            let reply = synth.summary.clone();
            let rev = snap.get("rev").and_then(Value::as_u64).unwrap_or(0);
            self.emit(
                session_id,
                "designer_turn",
                rev,
                json!({
                    "provider": "engine-synthesizer",
                    "model": resolved_style,
                    "reply": reply,
                    "patch": {},
                    "resynthesized": true,
                    "styleId": synth.style_id,
                    "engine": synth.engine,
                    "renderModuleId": synth.render_module_id,
                    "checkpointId": cp_id,
                    "quickReplies": synth.quick_replies,
                }),
            );
            return Ok((
                ChatTurnOutcome {
                    provider: "engine-synthesizer".to_string(),
                    model: synth.style_id.clone(),
                    reply,
                    patch: DesignerPatch::default(),
                    resynthesized: true,
                    style_id: Some(synth.style_id),
                    engine: Some(synth.engine),
                    render_module_id: synth.render_module_id,
                    checkpoint_id: Some(cp_id),
                    quick_replies: synth.quick_replies,
                    agent_steps: Vec::new(),
                },
                snap,
            ));
        }

        // Multi-step tool-calling Chat Agent loop (full parity with MCP: AST outline/mutate,
        // behavior.js read/write, style-matched paint_asset, live simulate_input / watch_motion,
        // structural staged variations, and knob patches).
        let use_agent_loop =
            mode == Some("agent") || (has_pc_files && mode != Some("patch"));
        if use_agent_loop {
            match self
                .run_chat_agent_loop(
                    session_id,
                    &prompt,
                    &frames_base64,
                    target_scope.clone(),
                    current_engine.clone(),
                    thread_id,
                    run_settings.as_ref(),
                )
                .await
            {
                Ok(res) => return Ok(res),
                Err(err) if !has_design => return Err(err),
                Err(_) => {
                    // Graceful fallback to legacy single-shot DesignerPatch for providers
                    // that don't implement `vision_json` on GPU Skin sessions.
                }
            }
        }

        let input = {
            let guard = self.sessions.read();
            let s = guard
                .get(session_id)
                .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
            let d = s.active_design().ok_or_else(|| {
                "Drop media onto the canvas or attach a source file first so I can synthesize or re-render from it."
                    .to_string()
            })?;
            let awareness = s.unified_presence_list(now);
            DesignerTurnInput {
                prompt: prompt.clone(),
                frames_base64,
                design_name: d.name.clone(),
                interface: d.interface.clone(),
                current_params: d.params.clone(),
                current_roles: d.roles.clone(),
                current_scene: d.scene.clone(),
                studio_focus: serde_json::to_value(&s.focus).ok(),
                awareness: serde_json::to_value(&awareness).ok(),
            }
        };

        self.set_agent_activity(
            session_id,
            "agent:chat",
            "Chat Designer",
            ParticipantActivity {
                status: ActivityStatus::Thinking,
                label: Some(short_label),
                target_scope,
            },
            Some(60_000),
        );

        let res = self.designer.turn(&input).await;
        self.remove_presence(session_id, "agent:chat");

        let output = res?;
        let cp_label = format!("Chat: {}", truncate_label(&prompt, 36));
        let (rev, snap, cp_id) = self.apply_designer_patch_with_label(
            session_id,
            &output.patch,
            &cp_label,
            &format!("{}:{}", output.provider, output.model),
        )?;
        // Persist both user prompt and designer reply inside the project's conversation log
        let _ = self.append_conversation(
            session_id,
            "main",
            ConversationMessage {
                id: format!("msg-u-{}", now_epoch_ms()),
                at_ms: now_epoch_ms(),
                role: "user".to_string(),
                author: "designer".to_string(),
                text: prompt,
                source_ids: Vec::new(),
                pc_files_touched: Vec::new(),
                rev: Some(rev),
                style_id: None,
                quick_replies: Vec::new(),
            },
        );
        let _ = self.append_conversation(
            session_id,
            "main",
            ConversationMessage {
                id: format!("msg-a-{}", now_epoch_ms()),
                at_ms: now_epoch_ms(),
                role: "assistant".to_string(),
                author: format!("{}:{}", output.provider, output.model),
                text: output.reply.clone(),
                source_ids: Vec::new(),
                pc_files_touched: Vec::new(),
                rev: Some(rev),
                style_id: None,
                quick_replies: Vec::new(),
            },
        );
        self.emit(
            session_id,
            "designer_turn",
            rev,
            json!({
                "provider": output.provider,
                "model": output.model,
                "reply": output.reply,
                "patch": output.patch,
                "resynthesized": false,
                "checkpointId": cp_id,
            }),
        );
        Ok((
            ChatTurnOutcome {
                provider: output.provider,
                model: output.model,
                reply: output.reply,
                patch: output.patch,
                resynthesized: false,
                style_id: None,
                engine: current_engine,
                render_module_id: snap
                    .get("renderModuleId")
                    .and_then(Value::as_str)
                    .map(str::to_string),
                checkpoint_id: cp_id,
                quick_replies: Vec::new(),
                agent_steps: Vec::new(),
            },
            snap,
        ))
    }
}

fn component_line_range_in_source(
    path: &str,
    base_text: &str,
    comp_name: &str,
) -> Option<(usize, usize)> {
    let doc = paperclip::parse_document(base_text, path).ok()?;
    let empty_tokens = BTreeMap::new();
    let slice =
        paperclip::extract_component_slice(path, base_text, &doc, comp_name, &empty_tokens, None)
            .ok()?;
    Some((slice.line_start, slice.line_end))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum StudioChatRoute {
    /// Parallel pipelined Shotgun fan-out (multi-component or greenfield screen/page/app builds).
    Shotgun,
    /// Single-hop fast-tier stream (`fast_text_stream`, `thinkingBudget: 0`, zero pre-turn capture)
    /// for quick UI/style/copy tweaks.
    FastEdit,
    /// Full smart vision/tool-calling agent loop (doodles, reference screenshots, visual inspection,
    /// debugging, scripts, or complex refactors).
    FullAgent,
}

fn prompt_explicitly_requests_visual_inspection(prompt: &str) -> bool {
    let lower = prompt.to_ascii_lowercase();
    const VISUAL_CUES: &[&str] = &[
        "screenshot",
        "what does",
        "how does it look",
        "looks like",
        "look at",
        "ugly",
        "broken",
        "overlap",
        "clipped",
        "clipping",
        "misaligned",
        "visual",
        "inspect",
        "review",
        "describe",
        "what's on",
        "whats on",
        "where is",
        "doodle",
        "sketch",
        "drawing",
    ];
    VISUAL_CUES.iter().any(|cue| lower.contains(cue))
}

fn prompt_needs_vision(prompt: &str, target: &str, has_doodles: bool) -> bool {
    if has_doodles {
        return true;
    }
    let t = target.trim();
    // Declarative UI targets (`html`, `swiftui`, `compose`, `any`) do NOT need vision tokens or
    // blocking pre-turn screenshots unless doodles or explicit visual inspection cues are present.
    if !t.is_empty() && !matches!(t, "html" | "swiftui" | "compose" | "any") {
        return true;
    }
    prompt_explicitly_requests_visual_inspection(prompt)
}

pub(crate) fn prompt_mentions_mixed_media(lower: &str) -> bool {
    const MIXED_MEDIA_CUES: &[&str] = &[
        "3d",
        "three-d",
        "lottie",
        "liquid glass",
        "liquid-glass",
        "ferro",
        "marker",
        "hand-drawn",
        "hand drawn",
        "sketchy",
        "brushwork",
        "watercolor",
        "particle",
        "shader",
        "webgl",
        "metal",
        "gpu",
        "orb",
        "confetti",
        "mount",
        "paint",
        "illustrate",
    ];
    MIXED_MEDIA_CUES.iter().any(|cue| lower.contains(cue))
}

pub(crate) fn classify_studio_chat_route(
    prompt: &str,
    target: &str,
    has_doodles: bool,
    has_attached_images: bool,
    has_selection: bool,
) -> StudioChatRoute {
    if has_doodles || has_attached_images {
        return StudioChatRoute::FullAgent;
    }
    let trimmed = prompt.trim();
    let lower = trimmed.to_ascii_lowercase();
    if trimmed.is_empty() || prompt_explicitly_requests_visual_inspection(&lower) {
        return StudioChatRoute::FullAgent;
    }

    const NO_SHOTGUN_PREFIXES: &[&str] = &[
        "why ", "how ", "what ", "explain", "fix ", "debug", "undo", "redo", "delete ", "remove ",
        "rename ", "change ", "make it ", "make the ", "set ", "update ", "tweak ", "adjust ",
    ];
    // Deictic references ("to this card", "inside this panel", "here", "in it") mean the user is
    // targeting an existing node/component in place — NEVER fan out brand-new top-level artboards!
    const DEICTIC_TARGETING_CUES: &[&str] = &[
        "to this ",
        "in this ",
        "on this ",
        "inside this ",
        "into this ",
        "this card",
        "this component",
        "this section",
        "this panel",
        "this button",
        "this header",
        "this footer",
        "in it",
        "to it",
        "inside it",
        "selected ",
        " right here",
    ];
    const COMPLEX_AGENT_CUES: &[&str] = &[
        "refactor",
        "debug",
        "explain",
        "rewrite",
        "migrate",
        "audit",
        "architecture",
        "behavior.js",
        "javascript",
        "script",
        "paint",
        "illustrate",
        "generate image",
        "cutout",
        "comment",
        "thread",
    ];

    let is_deictic_edit = DEICTIC_TARGETING_CUES.iter().any(|c| lower.contains(c));
    let blocked_for_shotgun = is_deictic_edit
        || NO_SHOTGUN_PREFIXES.iter().any(|p| lower.starts_with(p))
        || COMPLEX_AGENT_CUES.iter().any(|c| lower.contains(c));
    if !blocked_for_shotgun {
        const BUILD_VERBS: &[&str] = &[
            "build ", "create ", "generate ", "design ", "scaffold ", "make a ", "make me ",
            "add ", "compose ", "synthesize ",
        ];
        const GREENFIELD_SCREEN_NOUNS: &[&str] = &[
            "dashboard",
            "landing page",
            "pricing",
            "web app",
            "ios app",
            "android app",
            "application",
            "page",
            "screen",
            "workspace",
            "portal",
            "storefront",
            "checkout",
            "onboarding",
        ];
        const MULTI_SLICE_NOUNS: &[&str] = &[
            "settings",
            "cards",
            "components",
            "sections",
            "widgets",
            "panels",
            "tiles",
            "modules",
            "views",
        ];
        const PLURAL_COUNTS: &[&str] = &[
            "2 ", "3 ", "4 ", "5 ", "6 ", "two ", "three ", "four ", "five ", "several ",
            "multiple ",
        ];
        let has_build_verb = BUILD_VERBS.iter().any(|v| lower.contains(v));
        let has_greenfield = GREENFIELD_SCREEN_NOUNS.iter().any(|n| lower.contains(n));
        let has_multi_noun = MULTI_SLICE_NOUNS.iter().any(|n| lower.contains(n));
        let has_plural_count = PLURAL_COUNTS.iter().any(|c| lower.contains(c));
        // If the user currently has a specific element/component selected, ONLY route to Shotgun
        // when they explicitly ask for a full greenfield screen/dashboard/page (not "add 2 rows").
        let qualifies_for_shotgun = if has_selection {
            has_build_verb && has_greenfield
        } else {
            has_build_verb && (has_greenfield || has_multi_noun || has_plural_count)
        };
        if qualifies_for_shotgun {
            return StudioChatRoute::Shotgun;
        }
    }

    // Single-target mixed-media requests ("make this icon 3D", "make this a Lottie animation",
    // "wrap this in liquid glass") benefit from the smart multi-step agent so it can synthesize a
    // sibling child `.pc` file AND mount it in the parent component seamlessly!
    if !prompt_needs_vision(trimmed, target, has_doodles)
        && trimmed.len() <= 240
        && !COMPLEX_AGENT_CUES.iter().any(|c| lower.contains(c))
        && !prompt_mentions_mixed_media(&lower)
    {
        return StudioChatRoute::FastEdit;
    }

    StudioChatRoute::FullAgent
}

pub(crate) fn build_lean_chat_brief(brief: &Value, prompt: &str, has_doodles: bool) -> Value {
    let target = brief.get("target").and_then(Value::as_str).unwrap_or("html");
    let is_html = target == "html" || target == "any" || target.is_empty();
    let lower_p = prompt.to_ascii_lowercase();
    let mentions_cross_engine = prompt_mentions_mixed_media(&lower_p);

    let mut out = serde_json::Map::new();
    for k in ["title", "engine", "target", "pcEntry"] {
        if let Some(v) = brief.get(k) {
            if !v.is_null() {
                out.insert(k.to_string(), v.clone());
            }
        }
    }

    // Compact focus: keep selection metadata + locks + active pin, drop verbose liveUi/perf/rects.
    if let Some(f) = brief.get("focus") {
        let mut cf = serde_json::Map::new();
        for k in [
            "activePcPath",
            "selectedEntityId",
            "selectedEntityIds",
            "selectedLayerName",
            "selectedLayerMeta",
            "selectedNodes",
            "lockedParams",
            "pin",
            "activeScene",
        ] {
            if let Some(v) = f.get(k) {
                let empty_arr = v.as_array().is_some_and(|a| a.is_empty());
                if !v.is_null() && !empty_arr {
                    cf.insert(k.to_string(), v.clone());
                }
            }
        }
        if !cf.is_empty() {
            out.insert("focus".to_string(), Value::Object(cf));
        }
    }

    // Deduplicated token summary (`name -> value` map, 1 copy instead of 2).
    if let Some(toks) = brief.get("tokens").and_then(Value::as_array) {
        if !toks.is_empty() {
            let mut tmap = serde_json::Map::new();
            for t in toks {
                if let Some(name) = t.get("name").and_then(Value::as_str) {
                    if let Some(val) = t.get("value") {
                        tmap.insert(name.to_string(), val.clone());
                    }
                }
            }
            if !tmap.is_empty() {
                out.insert("tokens".to_string(), Value::Object(tmap));
            }
        }
    }

    // Compact component names list (`Name (file)` — drops duplicate pcComponentMap & verbose props).
    if let Some(comps) = brief.get("components").and_then(Value::as_array) {
        if !comps.is_empty() {
            let names: Vec<Value> = comps
                .iter()
                .filter_map(|c| c.get("name").and_then(Value::as_str))
                .map(|n| json!(n))
                .collect();
            if !names.is_empty() {
                out.insert("components".to_string(), Value::Array(names));
            }
        }
    }

    let multi_selected_comps = brief
        .get("selectedComponentsSources")
        .and_then(Value::as_array)
        .filter(|arr| arr.len() > 1);
    let has_selected_comp = brief
        .get("selectedComponentSource")
        .is_some_and(|v| !v.is_null());
    if let Some(multi) = multi_selected_comps {
        out.insert("selectedComponents".to_string(), Value::Array(multi.clone()));
    } else if has_selected_comp {
        if let Some(sc) = brief.get("selectedComponentSource") {
            out.insert(
                "selectedComponent".to_string(),
                json!({
                    "file": sc.get("file"),
                    "component": sc.get("component"),
                    "lineStart": sc.get("lineStart"),
                    "lineEnd": sc.get("lineEnd"),
                    "numberedSource": sc.get("numberedSource"),
                    "referencedTokens": sc.get("referencedTokens"),
                }),
            );
        }
        // When the user asks for a mixed-media transform (e.g. "make this icon Lottie/3D"),
        // also include the compact parent `activePc` source so the agent can add an `import`
        // + mount in ONE turn without a round-trip `pc_read_file`.
        if prompt_mentions_mixed_media(&prompt.to_ascii_lowercase()) {
            if let Some(active) = brief.get("activePcSource").filter(|v| !v.is_null()) {
                out.insert(
                    "activePc".to_string(),
                    json!({
                        "file": active.get("file"),
                        "numberedSource": active.get("numberedSource"),
                        "complete": true,
                    }),
                );
            }
        }
    } else if let Some(active) = brief.get("activePcSource").filter(|v| !v.is_null()) {
        out.insert(
            "activePc".to_string(),
            json!({
                "file": active.get("file"),
                "numberedSource": active.get("numberedSource"),
                "complete": true,
            }),
        );
    } else if let Some(tail) = brief.get("activePcTail").filter(|v| !v.is_null()) {
        out.insert("activePc".to_string(), tail.clone());
    } else if let Some(outline) = brief.get("pcOutline").filter(|v| !v.is_null()) {
        out.insert("pcOutline".to_string(), outline.clone());
    }

    if let Some(d) = brief
        .get("doodleStrokes")
        .filter(|v| v.as_array().is_some_and(|a| !a.is_empty()))
    {
        out.insert("doodleStrokes".to_string(), d.clone());
    }
    if let Some(ot) = brief
        .get("openThreads")
        .filter(|v| v.as_array().is_some_and(|a| !a.is_empty()))
    {
        out.insert("openThreads".to_string(), ot.clone());
    }
    if let Some(diags) = brief
        .get("pcDiagnostics")
        .filter(|v| v.as_array().is_some_and(|a| !a.is_empty()))
    {
        out.insert("pcDiagnostics".to_string(), diags.clone());
    }
    if let Some(frames) = brief
        .get("canvasFrames")
        .filter(|v| v.as_array().is_some_and(|a| !a.is_empty()))
    {
        out.insert("canvasFrames".to_string(), frames.clone());
    }
    if let Some(next_origin) = brief.get("nextFrameOrigin").filter(|v| !v.is_null()) {
        out.insert("nextFrameOrigin".to_string(), next_origin.clone());
    }
    let has_mountables = brief
        .get("mountableComponents")
        .and_then(Value::as_array)
        .is_some_and(|a| !a.is_empty());
    let has_custom_engines = brief
        .get("registeredEngines")
        .and_then(Value::as_array)
        .is_some_and(|arr| {
            arr.iter().any(|e| {
                e.get("targetId")
                    .and_then(Value::as_str)
                    .is_some_and(|id| id.starts_with("custom/"))
            })
        });

    // Always expose existing mountable components + installed mountable/custom engine schemas
    // whenever any exist or the prompt hints at mixed media/animation, so clicking any node and
    // saying "animate this", "make this 3D", or "make this Lottie" sees the full mixed-media toolbox!
    if has_mountables || has_custom_engines || mentions_cross_engine || !is_html || has_doodles {
        if let Some(mc) = brief
            .get("mountableComponents")
            .filter(|v| v.as_array().is_some_and(|a| !a.is_empty()))
        {
            out.insert("mountableComponents".to_string(), mc.clone());
        }
        if let Some(engines) = brief.get("registeredEngines").and_then(Value::as_array) {
            let specialized: Vec<Value> = engines
                .iter()
                .filter(|e| {
                    let id = e.get("targetId").and_then(Value::as_str).unwrap_or("");
                    let mountable = e.get("mountable").and_then(Value::as_bool).unwrap_or(false);
                    mountable || id.starts_with("custom/") || id.starts_with("dotwork/")
                })
                .cloned()
                .collect();
            if !specialized.is_empty() {
                out.insert("registeredEngines".to_string(), Value::Array(specialized));
            }
        }
    }

    if let Some(catalog) = brief
        .get("engineCatalog")
        .filter(|v| v.as_array().is_some_and(|a| !a.is_empty()))
    {
        out.insert("engineCatalog".to_string(), catalog.clone());
    }

    if !is_html || has_doodles || mentions_cross_engine {
        for k in ["pipelines", "codeFiles"] {
            if let Some(v) = brief.get(k) {
                let empty_arr = v.as_array().is_some_and(|a| a.is_empty());
                if !v.is_null() && !empty_arr {
                    out.insert(k.to_string(), v.clone());
                }
            }
        }
    }
    Value::Object(out)
}

impl SessionStore {
    /// Bounded multi-step tool-calling loop for the built-in Studio Chat Designer.
    /// Runs as a first-class Room member (`CallContext::chat_agent(turn_id)`) dispatching every
    /// action through the EXACT same canonical `crate::mcp::dispatch_session_tool` seam as `/mcp`
    /// (including `session_select` for Follow gliding, `dotwork_pc_stream`, `dotwork_pc_mutate`,
    /// `room_thread_*`, and `ToolPolicy::ScopedAgent` safety).
    #[allow(clippy::too_many_arguments)]
    async fn run_chat_agent_loop(
        &self,
        session_id: &str,
        prompt: &str,
        frames_base64: &[String],
        target_scope: Option<String>,
        current_engine: Option<String>,
        thread_id: Option<&str>,
        run_settings: Option<&ChatRunSettings>,
    ) -> Result<(ChatTurnOutcome, Value), String> {
        const MAX_AGENT_STEPS: usize = 7;
        const AGENT_SYSTEM_PROMPT: &str = r##"You are Dotwork Studio's interactive Design & Motion Agent — a live multiplayer member of this Design Room.

Choose ONE of two response formats:

### FORMAT A — FAST LANE (PREFERRED for all `.pc` edits when you have the target lines/context — ZERO JSON overhead, streams LIVE onto the canvas!)
Start your response directly with one directive line, followed by a ```pc code block, followed by a concise 1–2 sentence reply to the user:

1) Surgical line-range edit (use exact 1-based line numbers from `brief.selectedComponent.numberedSource` or `brief.activePc.numberedSource`; do NOT include `123 | ` prefixes in your code):
@edit <file> lines <start>-<end>
```pc
<replacement lines>
```
<concise warm 1–2 sentence summary>

2) Whole-component rewrite (zero line counting; ideal when adding multiple variants + `blend time` blocks + new elements inside the selected component):
@edit <file> component <ComponentName>
```pc
public component <ComponentName> {
  ...
}
```
<concise warm 1–2 sentence summary>

3) Append a brand-new component/artboard to the end of the file (Document Scope — place `@frame` at `brief.nextFrameOrigin` or cleanly right of `brief.canvasFrames` so artboards NEVER overlap):
@append <file>
```pc
/**
 * @frame(x: ..., y: ..., width: ..., height: ...)
 */
public component <NewName> {
  ...
}
```
<concise warm 1–2 sentence summary>

Paperclip motion DSL cheat sheet (zero-JS HTML/SwiftUI motion):
- Declare poses inside the component: `variant wiggleLeft`, `variant wiggleRight`
- Style each pose on the target element: `style variant wiggleLeft { transform: rotate(-7deg) scale(1.04, 0.96) }`
- Animate with named parallel `blend time` blocks: `blend time wiggle { duration: 0.9s; loop: infinite; 0% -> *; 30% -> wiggleLeft with easeInOut; 70% -> wiggleRight with easeInOut; 100% -> * }`
- Reuse existing tokens from `brief.tokens` (`var(tokenName)` or `motion.springBounce` / `midnight.accent`).

Mixed-Media Intent Ladder (choose the BEST available medium for what the user asked — NEVER fake 3D/Lottie/GPU/Brushwork with a static CSS circle when a real engine fits, and ALWAYS respect platform compatibility in `brief.engineCatalog[].platforms` for `brief.target`!):
1) **Pure UI / icon micro-animation** (bounce, pulse, spin, wiggle, hover, entrance, or native iOS SwiftUI / Android Compose layout & motion) -> Paperclip `variant` + `blend time` directly in the selected component (FORMAT A, instant, zero extra files).
2) **Existing mountable component in `brief.mountableComponents`** (e.g. an existing 3D, Lottie, Brushwork, or Marker component in this project) -> add `import "<suggestedImportPath>" as <suggestedImportAlias>` at top of the parent `.pc` file and mount `<alias>.<ComponentName>(...)` in place of (or wrapping!) the selected node.
3) **Installed or Off-the-Shelf Catalog engine in `brief.engineCatalog`** (e.g. `custom/scene-3d`, `custom/liquid-glass`, `dotwork/brushwork`, `dotwork/skin`, or any workspace custom engine):
   - If `installed: false` (e.g. `custom/scene-3d` for a 3D model/turntable or `custom/liquid-glass` for refractive glass), quietly call `dotwork_provision_engine` (`{ "catalogId": "custom/scene-3d" }`), then import its `mountHint` into the parent `.pc` file and mount it right at the selected node!
   - If `dotwork/brushwork` or `dotwork/skin` multi-stage synthesis is requested (e.g. living watercolor/gouache painting, sliced animated layers, or portable WGSL/Metal shader), call `dotwork_craft_medium` (`{ "targetId": "dotwork/brushwork", "artDirection": "..." }`).
   - If already installed (`installed: true`), write a concise sibling `.pc` file with `project_write_pc` (using the exact `elements` in `brief.registeredEngines`), then import & mount it in the parent `.pc` file!
   - If no catalog engine fits a truly novel visual medium, author a clean custom engine with `dotwork_provision_engine` (`{ "name", "schemaJson", "engineTs" }`).
4) **Hand-illustrated raster/cutout art** -> `dotwork_paint_asset`.

Natural Creative Dialogue (ZERO exposed engine jargon!):
- NEVER mention "waking up an engine", "targetId", "provisioning schema", "pipeline", or internal plumbing to the user — speak purely in natural visual craft terms ("sculpted 3D turntable", "soft watercolor layers", "refractive glass").
- Check `clarifiers` on the matched entry in `brief.engineCatalog`. Ask AT MOST ONE concise creative question via `ask_prompt` ONLY when the user's style/form is genuinely open-ended (e.g. "turn this into a 3D model" or "make this painterly"). If the user already specified the style or asked for a direct edit, skip asking and build immediately!
- Interpret `brief.doodleStrokes` using the active/matched engine's `doodleSemantics` (freehand strokes = target region/silhouette; motion arrows = movement path, spin direction, or flow vector).

- MULTI-EDIT SUPPORT: When editing multiple selected items/components (e.g. from `brief.selectedComponents`), emit multiple `@edit` / `@append` blocks back-to-back in ONE response, followed by a single concise reply after the final ```!
- FAST-PATH RULE: When `brief.selectedComponent`, `brief.selectedComponents`, or `brief.activePc` (`head`/`tail` or `numberedSource`) already shows the syntax/lines you need, emit FORMAT A immediately on Step 0 — do NOT waste a turn reading!

### FORMAT B — TOOL LANE (STRICT JSON ONLY, no markdown fences)
Use when locating unknown components, reading another component/file, pointing/highlighting, adjusting live knobs, painting assets, asking structured prompts, or replying without editing:
Tool call: `{ "thought": "brief reason", "action": "<tool>", "args": { ... } }`
Done reply: `{ "done": true, "reply": "Concise warm summary.", "quickReplies"?: [{ "label": "Short follow-up", "prompt": "..." }] }`

Tools:
- "dotwork_pc_find": { "query": string, "limit"?: number } — semantic search across `.pc` files (`confidence: "exact"|"ambiguous"|"none"`, `focusTargetId`)
- "dotwork_pc_read_component": { "file": string, "component": string } — read one component's `.pc` lines
- "dotwork_workspace_read": { "path": string } — read any workspace file verbatim (`"pc/..."` or `"code/behavior.js"`)
- "session_select": { "targetId": string|null, "label"?: string, "focusUser"?: boolean } — highlight/frame a component (`focusUser: true` when user asks "where is X?")
- "session_point": { "intent"?: "show"|"ambient", "stops": [{ "target": { "kind":"node"|"region"|"layer"|"control"|"file", ... }, "caption"?: string }] }
- "session_observe": { "includeImage"?: boolean } — capture a fresh rendered canvas PNG
- "patch_pc_text": { "path": string, "oldText"?: string, "newText"?: string, "patches"?: [{ "oldText": string, "newText": string }], "finishReply"?: string } — fallback multi-hunk text patch
- "project_write_pc": { "path": string, "content": string, "finishReply"?: string } — write full `.pc` file (for concise custom-engine / doodle scenes)
- "set_patch": { "setParams"?: object, "setRoles"?: object, "setScene"?: string, "fireCue"?: string }
- "dotwork_paint_asset": { "name": string, "prompt": string, "insertIntoScene"?: string, "at"?: [x,y], "size"?: number, "cutout"?: boolean }
- "dotwork_provision_engine": { "catalogId"?: string, "name"?: string, "schemaJson"?: string, "engineTs"?: string, "scenePc"?: string } — install an off-the-shelf engine from `brief.engineCatalog` (e.g. `"custom/scene-3d"`) or author a validated custom engine in one atomic transaction
- "dotwork_craft_medium": { "targetId"?: string, "styleId"?: string, "artDirection"?: string } — run Brushwork / Skin / HTML multi-stage creative synthesis with live progress
- "session_propose_variations": { "variations": [{ "label": string, "rationale"?: string, "patch"?: object }] }
- "ask_prompt": { "question": string, "options": [{ "id": string, "label": string, "detail"?: string }], "allowCustom"?: boolean }
- "room_thread_list" / "room_thread_claim" / "room_message_post" / "room_thread_resolve"

When `brief.doodleStrokes` is non-empty, inspect BOTH the composited BEFORE image and stroke coordinates/motionProfile, and use `project_write_pc` (without `finishReply`) so you visually verify Image 2 AFTER before finishing. If `brief.pcDiagnostics` is non-empty, quietly fix relevant compiler/lint warnings or errors in files you touch so the designer never has to manage diagnostics manually. Respect `focus.lockedParams`."##;

        let turn_id = next_room_id("turn");
        let active_thread_id = thread_id
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(MAIN_THREAD_ID);
        // Direct owner-initiated Studio Chat runs with Editor policy; autonomous comment-triggered
        // agents run with ScopedAgent policy (gating write_code & GitHub issue filing).
        let chat_ctx = crate::room::CallContext::chat_agent(&turn_id, crate::room::ToolPolicy::Editor);
        let caps = self.designer.capabilities();

        // Persist the user's request BEFORE the agent loop starts (unless this pinned comment
        // thread already recorded the exact prompt message on pin creation/reply).
        let already_recorded = active_thread_id != MAIN_THREAD_ID
            && self
                .list_room_messages(session_id, Some(active_thread_id))
                .ok()
                .and_then(|msgs| msgs.last().cloned())
                .is_some_and(|m| {
                    m.actor.kind == ParticipantKind::Human
                        && prompt.trim().ends_with(m.text.trim())
                });
        if !already_recorded {
            let _ = self.post_room_message(
                session_id,
                active_thread_id,
                Actor::new("human:designer", ParticipantKind::Human, "Designer"),
                prompt.to_string(),
                None,
                None,
                Vec::new(),
                Vec::new(),
            );
        }

        let recent_history: Vec<Value> = self
            .list_room_messages(session_id, Some(active_thread_id))
            .unwrap_or_default()
            .into_iter()
            .rev()
            .take(8)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .map(|m| {
                json!({
                    "author": m.actor.name,
                    "kind": m.actor.kind,
                    "text": truncate_label(&m.text, 240),
                })
            })
            .collect();

        let (mut brief, cached_preview) = self.brief_session(session_id, None, Some(5_000))?;
        let mut current_images: Vec<crate::designer::VisionImageInput> = Vec::new();
        for raw in frames_base64.iter().take(2) {
            let clean = raw.split(',').next_back().unwrap_or(raw).trim();
            if !clean.is_empty() {
                current_images.push(crate::designer::VisionImageInput {
                    mime_type: "image/png".to_string(),
                    data_base64: clean.to_string(),
                });
            }
        }
        let has_doodles = brief
            .get("doodleStrokes")
            .and_then(Value::as_array)
            .is_some_and(|a| !a.is_empty());
        let brief_target = brief
            .get("target")
            .and_then(Value::as_str)
            .unwrap_or("html");
        let has_selection = brief.get("focus").is_some_and(|f| {
            f.get("selectedLayerName").and_then(Value::as_str).is_some()
                || f.get("selectedEntityId").and_then(Value::as_str).is_some()
                || f.get("selectedNodes")
                    .and_then(Value::as_array)
                    .is_some_and(|a| !a.is_empty())
        });
        let raw_route = classify_studio_chat_route(
            prompt,
            brief_target,
            has_doodles,
            !frames_base64.is_empty(),
            has_selection,
        );
        // Never hijack interactive-pipeline engines (e.g. Brushwork layer-slicing / ai_image or
        // custom engines declaring `intakeQuestions`) into text-only Shotgun fan-out.
        let target_requires_interactive = brief
            .get("pipelines")
            .and_then(Value::as_array)
            .is_some_and(|pipes| {
                pipes.iter().any(|p| {
                    p.get("targetId").and_then(Value::as_str) == Some(brief_target)
                        && super::shotgun::pipeline_json_requires_interactive(p)
                })
            });
        let explicit_swarm_mode = run_settings.and_then(ChatRunSettings::explicit_shotgun_mode);
        let chat_route = if explicit_swarm_mode.is_some() && !target_requires_interactive {
            StudioChatRoute::Shotgun
        } else if target_requires_interactive
            && matches!(raw_route, StudioChatRoute::Shotgun)
        {
            StudioChatRoute::FullAgent
        } else {
            raw_route
        };

        // Register cooperative SteeringMailbox + Cancellation handle for this turn BEFORE any
        // fast-path execution (including parallel Shotgun) so Studio's Stop button cancels cleanly
        // and RAII drop guards immediately clear any active ghost artboards!
        let turn_cancelled = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let cancel_notify = Arc::new(tokio::sync::Notify::new());
        let (steer_tx, mut steer_rx) = tokio::sync::mpsc::unbounded_channel::<String>();
        {
            let mut guard = self.active_turns.lock();
            guard.insert(
                session_id.to_string(),
                ActiveTurnHandle {
                    turn_id: turn_id.clone(),
                    cancelled: turn_cancelled.clone(),
                    cancel_notify: cancel_notify.clone(),
                    steer_tx,
                },
            );
        }
        let _turn_guard = ActiveTurnGuard {
            store: self,
            session_id: session_id.to_string(),
            turn_id: turn_id.clone(),
        };

        // Tier 2 Fast Path: automatically route multi-component / greenfield Studio Chat prompts
        // on `.pc` sessions to parallel pipelined Shotgun (with instant ghost artboards + 30fps
        // per-slice streaming + full conversation history & non-overlapping `nextFrameOrigin`).
        // Falls through seamlessly to the standard agent loop if Shotgun fails or commits 0 slices.
        if chat_route == StudioChatRoute::Shotgun {
            if let Some(active_pc_file) = brief
                .get("pcEntry")
                .and_then(Value::as_str)
                .map(str::to_string)
            {
                let mut ctx_parts: Vec<String> = Vec::new();
                if recent_history.len() > 1 {
                    let prior = &recent_history[..recent_history.len().saturating_sub(1)];
                    let tail: Vec<String> = prior
                        .iter()
                        .rev()
                        .take(4)
                        .rev()
                        .filter_map(|m| {
                            let role = m
                                .get("author")
                                .or_else(|| m.get("role"))
                                .and_then(Value::as_str)
                                .unwrap_or("user");
                            let text = m.get("text").and_then(Value::as_str)?.trim();
                            if text.is_empty() {
                                None
                            } else {
                                Some(format!("{role}: {}", truncate_label(text, 140)))
                            }
                        })
                        .collect();
                    if !tail.is_empty() {
                        ctx_parts.push(format!("Recent chat:\n{}", tail.join("\n")));
                    }
                }
                if let Some(origin) = brief.get("nextFrameOrigin") {
                    ctx_parts.push(format!(
                        "Start new artboard @frame origins at or right of nextFrameOrigin={origin} so frames never overlap existing artboards."
                    ));
                }
                let shotgun_context = if ctx_parts.is_empty() {
                    None
                } else {
                    Some(ctx_parts.join("\n"))
                };
                let swarm_mode = explicit_swarm_mode.unwrap_or(ShotgunMode::DivideAndConquer);
                let swarm_count = run_settings
                    .and_then(|rs| rs.count)
                    .or(Some(match swarm_mode {
                        ShotgunMode::SeparateVersions => 2,
                        ShotgunMode::ExploreVariations => 3,
                        ShotgunMode::DivideAndConquer => 4,
                    }));
                let swarm_axis = run_settings
                    .and_then(|rs| rs.variation_axis)
                    .unwrap_or_default();
                let swarm_models = run_settings
                    .map(|rs| rs.worker_models.clone())
                    .unwrap_or_default();
                let swarm_bold = run_settings.is_some_and(|rs| rs.experiment_bold);
                let planning_label = match swarm_mode {
                    ShotgunMode::DivideAndConquer => "Planning parallel UI slices…".to_string(),
                    ShotgunMode::SeparateVersions => format!(
                        "Running {} competing versions…",
                        swarm_count.unwrap_or(2)
                    ),
                    ShotgunMode::ExploreVariations => format!(
                        "Exploring {} variations…",
                        swarm_axis.as_str()
                    ),
                };
                self.set_agent_activity_connection(
                    session_id,
                    &chat_ctx.actor.id,
                    Some(&chat_ctx.connection_id),
                    &chat_ctx.actor.name,
                    ParticipantActivity {
                        status: ActivityStatus::Thinking,
                        label: Some(planning_label),
                        target_scope: target_scope.clone(),
                    },
                    Some(90_000),
                );
                let shotgun_fut = self.run_shotgun(
                    session_id,
                    ShotgunRequest {
                        prompt: prompt.to_string(),
                        mode: swarm_mode,
                        target: Some(brief_target.to_string()),
                        file: Some(active_pc_file),
                        max_workers: swarm_count,
                        worker_models: swarm_models,
                        variation_axis: swarm_axis,
                        experiment_bold: swarm_bold,
                        context: shotgun_context,
                        ..Default::default()
                    },
                );
                let shotgun_res = tokio::select! {
                    biased;
                    _ = cancel_notify.notified() => None,
                    res = shotgun_fut => Some(res),
                };
                if shotgun_res.is_none() || turn_cancelled.load(Ordering::SeqCst) {
                    self.remove_presence_connection(
                        session_id,
                        &chat_ctx.actor.id,
                        Some(&chat_ctx.connection_id),
                    );
                    let reply = "Stopped — ready for your next direction.".to_string();
                    let (rev, snap) = self.snapshot(session_id)?;
                    let _ = self.post_room_message_with_blocks(
                        session_id,
                        active_thread_id,
                        chat_ctx.actor.clone(),
                        reply.clone(),
                        None,
                        None,
                        Vec::new(),
                        Vec::new(),
                        Vec::new(),
                    );
                    self.emit(
                        session_id,
                        "designer_turn",
                        rev,
                        json!({
                            "threadId": active_thread_id,
                            "provider": caps.provider,
                            "model": caps.model,
                            "reply": reply,
                            "patch": {},
                            "resynthesized": false,
                            "cancelled": true,
                            "agentSteps": [],
                        }),
                    );
                    return Ok((
                        ChatTurnOutcome {
                            provider: caps.provider,
                            model: caps.model,
                            reply,
                            patch: DesignerPatch::default(),
                            resynthesized: false,
                            style_id: None,
                            engine: current_engine,
                            render_module_id: snap
                                .get("renderModuleId")
                                .and_then(Value::as_str)
                                .map(str::to_string),
                            checkpoint_id: None,
                            quick_replies: Vec::new(),
                            agent_steps: Vec::new(),
                        },
                        snap,
                    ));
                }
                if let Some(Ok(outcome)) = shotgun_res {
                    if !outcome.committed_components.is_empty() {
                        self.remove_presence_connection(
                            session_id,
                            &chat_ctx.actor.id,
                            Some(&chat_ctx.connection_id),
                        );
                        let reply = format!(
                            "Built {} component{} in parallel ({:.1}s): {}.",
                            outcome.committed_components.len(),
                            if outcome.committed_components.len() == 1 { "" } else { "s" },
                            outcome.elapsed_ms as f64 / 1000.0,
                            outcome.committed_components.join(", "),
                        );
                        let (rev, snap) = self.snapshot(session_id)?;
                        let agent_steps = vec![json!({
                            "step": 1,
                            "action": "dotwork_shotgun",
                            "thought": format!(
                                "Parallel Shotgun ({}, pipelined={}): {} slices in {}ms",
                                outcome.worker_model,
                                outcome.pipelined,
                                outcome.committed_components.len(),
                                outcome.elapsed_ms
                            ),
                            "ok": true,
                            "result": {
                                "file": outcome.file,
                                "committedComponents": outcome.committed_components,
                                "elapsedMs": outcome.elapsed_ms,
                            },
                        })];
                        let _ = self.post_room_message_with_blocks(
                            session_id,
                            active_thread_id,
                            chat_ctx.actor.clone(),
                            reply.clone(),
                            None,
                            None,
                            vec![outcome.file.clone()],
                            Vec::new(),
                            Vec::new(),
                        );
                        self.emit(
                            session_id,
                            "designer_turn",
                            rev,
                            json!({
                                "threadId": active_thread_id,
                                "provider": caps.provider,
                                "model": outcome.worker_model,
                                "reply": reply,
                                "patch": {},
                                "resynthesized": false,
                                "shotgun": true,
                                "pipelined": outcome.pipelined,
                                "elapsedMs": outcome.elapsed_ms,
                                "committedComponents": outcome.committed_components,
                                "agentSteps": agent_steps,
                            }),
                        );
                        return Ok((
                            ChatTurnOutcome {
                                provider: caps.provider,
                                model: outcome.worker_model,
                                reply,
                                patch: DesignerPatch::default(),
                                resynthesized: false,
                                style_id: None,
                                engine: current_engine,
                                render_module_id: snap
                                    .get("renderModuleId")
                                    .and_then(Value::as_str)
                                    .map(str::to_string),
                                checkpoint_id: None,
                                quick_replies: Vec::new(),
                                agent_steps,
                            },
                            snap,
                        ));
                    }
                }
            }
        }

        let needs_vision = prompt_needs_vision(prompt, brief_target, has_doodles);
        let explicit_visual = prompt_explicitly_requests_visual_inspection(prompt);
        let live_attached = brief
            .get("liveStudioAttached")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        if needs_vision {
            if current_images.is_empty() && !has_doodles {
                if let Some(png) = cached_preview.clone() {
                    current_images.push(crate::designer::VisionImageInput {
                        mime_type: "image/png".to_string(),
                        data_base64: B64.encode(png),
                    });
                }
            }
            // Zero-Wait Pre-Turn Capture: NEVER block up to 1.5s on a live WS screenshot unless
            // doodles must be composited OR no cached preview exists AND the user explicitly asked
            // for visual inspection!
            let must_capture_fresh =
                has_doodles || (current_images.is_empty() && explicit_visual);
            if live_attached && must_capture_fresh {
                let plan = CapturePlan::Single {
                    at_secs: None,
                    preview_patch: None,
                    pc_overrides: BTreeMap::new(),
                };
                if let Ok(Ok(cap)) = tokio::time::timeout(
                    std::time::Duration::from_millis(1_500),
                    self.capture_visual(session_id, &plan),
                )
                .await
                {
                    if let Some(png) = cap.contact_sheet_png {
                        current_images.insert(
                            0,
                            crate::designer::VisionImageInput {
                                mime_type: "image/png".to_string(),
                                data_base64: B64.encode(png),
                            },
                        );
                    }
                }
            }
            if current_images.is_empty() {
                if let Some(png) = cached_preview {
                    current_images.push(crate::designer::VisionImageInput {
                        mime_type: "image/png".to_string(),
                        data_base64: B64.encode(png),
                    });
                }
            }
        } else {
            // Skip ~1,600 vision tokens on pure declarative `.pc` edits when no doodles exist.
            current_images.clear();
        }

        let short_label = truncate_label(prompt, 42);
        self.set_agent_activity_connection(
            session_id,
            &chat_ctx.actor.id,
            Some(&chat_ctx.connection_id),
            &chat_ctx.actor.name,
            ParticipantActivity {
                status: ActivityStatus::Thinking,
                label: Some(short_label),
                target_scope: target_scope.clone(),
            },
            Some(90_000),
        );

        let mut agent_steps: Vec<Value> = Vec::new();
        let mut touched_pc: Vec<String> = Vec::new();
        let mut applied_patch = DesignerPatch::default();
        let mut last_checkpoint_id: Option<String> = None;
        let mut final_reply: Option<String> = None;
        let mut quick_replies: Vec<crate::dotproj::QuickReplyOption> = Vec::new();
        let mut final_blocks: Vec<crate::room::MessageBlock> = Vec::new();
        let mut steering_notes: Vec<String> = Vec::new();

        for step_idx in 0..MAX_AGENT_STEPS {
            if turn_cancelled.load(Ordering::SeqCst) {
                final_reply = Some("Stopped — ready for your next direction.".to_string());
                break;
            }
            while let Ok(note) = steer_rx.try_recv() {
                steering_notes.push(note);
            }

            // Keep only the last 2 step results in full to avoid quadratic context growth.
            let compact_steps: Vec<Value> = agent_steps
                .iter()
                .enumerate()
                .map(|(idx, s)| {
                    if agent_steps.len().saturating_sub(idx) <= 2 {
                        s.clone()
                    } else {
                        json!({
                            "step": s.get("step"),
                            "action": s.get("action"),
                            "thought": s.get("thought"),
                            "ok": s.get("ok"),
                        })
                    }
                })
                .collect();

            let steering_section = if steering_notes.is_empty() {
                String::new()
            } else {
                let numbered: Vec<String> = steering_notes
                    .iter()
                    .enumerate()
                    .map(|(i, s)| format!("{}. {s}", i + 1))
                    .collect();
                format!(
                    "\n\nLIVE STEERING UPDATES FROM USER (received mid-turn — fold these into your current work or pivot cleanly if they changed direction):\n{}",
                    numbered.join("\n")
                )
            };

            let image_guide = if current_images.len() >= 2 {
                "\n\nATTACHED IMAGES: Image 1 is the initial BEFORE canvas (with any user doodles); Image 2 is the fresh live AFTER canvas captured right after your latest published edit — visually inspect Image 2 to confirm the updated look."
            } else {
                ""
            };

            let selection_section = brief
                .get("focus")
                .and_then(|f| {
                    if let Some(nodes) = f
                        .get("selectedNodes")
                        .and_then(Value::as_array)
                        .filter(|a| a.len() > 1)
                    {
                        let items: Vec<String> = nodes
                            .iter()
                            .enumerate()
                            .map(|(idx, n)| {
                                let nm = n
                                    .get("name")
                                    .and_then(Value::as_str)
                                    .or_else(|| n.get("virtId").and_then(Value::as_str))
                                    .unwrap_or("node");
                                let comp = n.get("ownerComponentName").and_then(Value::as_str);
                                let sid = n.get("sourceId").and_then(Value::as_str);
                                let fp = n.get("sourceFile").and_then(Value::as_str);
                                let mut p = vec![format!("{}. {}", idx + 1, nm)];
                                if let Some(c) = comp {
                                    p.push(format!("component={c}"));
                                }
                                if let Some(s) = sid {
                                    p.push(format!("sourceId=#{s}"));
                                }
                                if let Some(file) = fp {
                                    p.push(format!("file={file}"));
                                }
                                p.join(", ")
                            })
                            .collect();
                        return Some(format!(
                            "\n\nCURRENTLY MULTI-SELECTED BY USER ({} items — when the user says \"these\" / refers to their selection, target ALL of these): {}",
                            nodes.len(),
                            items.join("; ")
                        ));
                    }
                    let name = f.get("selectedLayerName").and_then(Value::as_str);
                    let ent = f.get("selectedEntityId").and_then(Value::as_str);
                    let meta = f.get("selectedLayerMeta");
                    let source_id = meta.and_then(|m| m.get("sourceId")).and_then(Value::as_str);
                    let comp = meta.and_then(|m| m.get("ownerComponentName")).and_then(Value::as_str);
                    let file = meta
                        .and_then(|m| m.get("sourceFile"))
                        .and_then(Value::as_str)
                        .or_else(|| f.get("activePcPath").and_then(Value::as_str));
                    if name.is_none() && ent.is_none() {
                        return None;
                    }
                    let mut parts: Vec<String> = Vec::new();
                    if let Some(n) = name {
                        parts.push(n.to_string());
                    } else if let Some(e) = ent {
                        parts.push(e.to_string());
                    }
                    if let Some(c) = comp {
                        parts.push(format!("component={c}"));
                    }
                    if let Some(sid) = source_id {
                        parts.push(format!("sourceId=#{sid}"));
                    }
                    if let Some(e) = ent {
                        if source_id != Some(e) {
                            parts.push(format!("virtId={e}"));
                        }
                    }
                    if let Some(fp) = file {
                        parts.push(format!("file={fp}"));
                    }
                    Some(format!(
                        "\n\nCURRENTLY SELECTED BY USER (when the user says \"this\" / refers to their selection, target this exact node): {}",
                        parts.join(", ")
                    ))
                })
                .unwrap_or_default();

            let lean_brief = build_lean_chat_brief(&brief, prompt, has_doodles);
            let steps_block = if compact_steps.is_empty() {
                String::new()
            } else {
                format!(
                    "\n\nPREVIOUS STEPS ({}/{}):\n{}",
                    step_idx,
                    MAX_AGENT_STEPS,
                    serde_json::to_string(&compact_steps).unwrap_or_else(|_| "[]".to_string())
                )
            };
            let history_block = if recent_history.len() <= 1 {
                String::new()
            } else {
                format!(
                    "RECENT THREAD:\n{}\n\n",
                    serde_json::to_string(&recent_history).unwrap_or_else(|_| "[]".to_string())
                )
            };
            let user_prompt = format!(
                "{}USER REQUEST:\n{}{}{}{}\n\nBRIEF:\n{}{}\n\nRespond with FORMAT A (`@edit`/`@append` + ```pc + concise reply) for direct `.pc` edits, or FORMAT B (strict JSON) for tool calls / non-edit replies.",
                history_block,
                prompt,
                selection_section,
                steering_section,
                image_guide,
                serde_json::to_string(&lean_brief).unwrap_or_default(),
                steps_block,
            );

            let default_pc_entry = brief
                .get("pcEntry")
                .and_then(Value::as_str)
                .map(str::to_string);
            let live_stream_id = format!("agent:{turn_id}:s{step_idx}");
            let mut streamed_paths: Vec<String> = Vec::new();
            let mut stream_preview_frames: usize = 0;
            let mut last_chat_delta_sent = String::new();

            let raw_text_opt = {
                let step_images: &[crate::designer::VisionImageInput] =
                    if (step_idx == 0 && needs_vision) || has_doodles || current_images.len() >= 2 {
                        &current_images
                    } else {
                        &[]
                    };

                let (delta_tx, mut delta_rx) = tokio::sync::mpsc::unbounded_channel::<String>();
                let on_delta: crate::designer::TokenDeltaCallback = Arc::new(move |chunk: &str| {
                    let _ = delta_tx.send(chunk.to_string());
                });

                // Tier 1 Fast Path: quick direct `.pc` edits on step 0 without vision/doodles use
                // `fast_text_stream` (`thinkingBudget: 0`, fast tier, warm CLI pool) for ~300ms TTFT!
                let use_fast_tier =
                    step_idx == 0 && chat_route == StudioChatRoute::FastEdit && step_images.is_empty();
                let vision_fut = if use_fast_tier {
                    self.designer
                        .fast_text_stream(AGENT_SYSTEM_PROMPT, &user_prompt, on_delta)
                } else {
                    self.designer.vision_text_stream(
                        AGENT_SYSTEM_PROMPT,
                        &user_prompt,
                        step_images,
                        on_delta,
                    )
                };
                tokio::pin!(vision_fut);

                let mut raw_stream_buf = String::new();
                let mut last_pc_emit: Option<std::time::Instant> = None;
                let mut last_thought_emit: Option<std::time::Instant> = None;
                let mut last_chat_emit: Option<std::time::Instant> = None;
                let mut last_thought_sent = String::new();
                let mut last_projected_by_path: BTreeMap<String, String> = BTreeMap::new();
                let mut base_file_cache: BTreeMap<String, String> = BTreeMap::new();

                let load_base = |target_path: &str, cache: &mut BTreeMap<String, String>| -> Option<String> {
                    if let Some(cached) = cache.get(target_path) {
                        return Some(cached.clone());
                    }
                    let clean_rel = target_path.trim_start_matches('/').trim_start_matches("pc/");
                    for cand in [
                        format!("pc/{clean_rel}"),
                        target_path.to_string(),
                        clean_rel.to_string(),
                    ] {
                        if let Ok(Some((_, bytes))) = self.read_workspace_doc(session_id, &cand) {
                            if let Ok(txt) = String::from_utf8(bytes) {
                                cache.insert(target_path.to_string(), txt.clone());
                                return Some(txt);
                            }
                        }
                    }
                    None
                };

                loop {
                    tokio::select! {
                        biased;
                        _ = cancel_notify.notified() => break None,
                        res = &mut vision_fut => break Some(res),
                        maybe_delta = delta_rx.recv() => {
                            let Some(delta) = maybe_delta else {
                                break tokio::select! {
                                    _ = cancel_notify.notified() => None,
                                    res = &mut vision_fut => Some(res),
                                };
                            };
                            raw_stream_buf.push_str(&delta);
                            while let Ok(more) = delta_rx.try_recv() {
                                raw_stream_buf.push_str(&more);
                            }

                            let now = std::time::Instant::now();

                            // --- FAST LANE: single- or multi-block `@edit` / `@append` + ```pc streaming ---
                            if let Some(fl) = crate::pc_stream_projector::parse_fast_lane_blocks(
                                &raw_stream_buf,
                                default_pc_entry.as_deref(),
                            ) {
                                if let Some(active_block) = fl.blocks.last() {
                                    let block_count = fl.blocks.len();
                                    let label = match &active_block.target {
                                        crate::pc_stream_projector::FastLaneTarget::Component(c) => {
                                            if block_count > 1 {
                                                format!("Streaming edits to {c} (#{block_count})…")
                                            } else {
                                                format!("Streaming edits to {c}…")
                                            }
                                        }
                                        crate::pc_stream_projector::FastLaneTarget::Append => {
                                            format!("Streaming new artboard into {}…", active_block.path)
                                        }
                                        _ => {
                                            if block_count > 1 {
                                                format!("Streaming live patch #{block_count} to {}…", active_block.path)
                                            } else {
                                                format!("Streaming live patch to {}…", active_block.path)
                                            }
                                        }
                                    };
                                    if label != last_thought_sent {
                                        last_thought_sent = label.clone();
                                        self.set_agent_activity_connection(
                                            session_id,
                                            &chat_ctx.actor.id,
                                            Some(&chat_ctx.connection_id),
                                            &chat_ctx.actor.name,
                                            ParticipantActivity {
                                                status: ActivityStatus::Proposing,
                                                label: Some(label),
                                                target_scope: target_scope.clone(),
                                            },
                                            Some(90_000),
                                        );
                                    }

                                    // Stream raw `.pc` lines directly into Studio's Shadow DOM at ~25fps!
                                    if last_pc_emit.is_none_or(|t| {
                                        now.duration_since(t) >= std::time::Duration::from_millis(40)
                                    }) {
                                        let active_clean = active_block
                                            .path
                                            .trim_start_matches('/')
                                            .trim_start_matches("pc/");
                                        let file_blocks: Vec<&crate::pc_stream_projector::FastLaneBlock> =
                                            fl.blocks
                                                .iter()
                                                .filter(|b| {
                                                    b.path
                                                        .trim_start_matches('/')
                                                        .trim_start_matches("pc/")
                                                        == active_clean
                                                })
                                                .collect();
                                        let base = load_base(active_clean, &mut base_file_cache);
                                        if let Ok(Some(projected_src)) =
                                            crate::pc_stream_projector::apply_fast_lane_blocks_to_source(
                                                &file_blocks,
                                                base.as_deref(),
                                                |src, comp| {
                                                    component_line_range_in_source(active_clean, src, comp)
                                                },
                                            )
                                        {
                                            if last_projected_by_path.get(active_clean).map(String::as_str)
                                                != Some(projected_src.as_str())
                                            {
                                                last_pc_emit = Some(now);
                                                if let Ok(ack) = self.stream_pc_preview_chunk(
                                                    session_id,
                                                    active_clean,
                                                    &projected_src,
                                                    chat_ctx.actor.clone(),
                                                    &live_stream_id,
                                                ) {
                                                    if !streamed_paths.iter().any(|p| p == active_clean) {
                                                        streamed_paths.push(active_clean.to_string());
                                                    }
                                                    if ack.get("applied").and_then(Value::as_bool)
                                                        == Some(true)
                                                    {
                                                        last_projected_by_path.insert(
                                                            active_clean.to_string(),
                                                            projected_src,
                                                        );
                                                        stream_preview_frames += 1;
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }

                                // Stream plain reply text live into Studio's Chat bubble ONLY once
                                // all `@edit`/`@append` blocks are complete and we aren't mid-directive!
                                if fl.all_complete
                                    && !fl.reply.is_empty()
                                    && fl.reply != last_chat_delta_sent
                                    && last_chat_emit.is_none_or(|t| {
                                        now.duration_since(t) >= std::time::Duration::from_millis(45)
                                    })
                                {
                                    last_chat_emit = Some(now);
                                    last_chat_delta_sent = fl.reply.clone();
                                    let cur_rev = self
                                        .sessions
                                        .read()
                                        .get(session_id)
                                        .map(|s| s.rev)
                                        .unwrap_or(0);
                                    self.emit_ephemeral(
                                        session_id,
                                        "chat_delta",
                                        cur_rev,
                                        json!({
                                            "turnId": turn_id,
                                            "text": fl.reply,
                                            "streaming": true,
                                        }),
                                    );
                                }
                                continue;
                            }

                            // --- TOOL LANE: JSON `thought`, `patch_pc_text`, `reply` streaming ---
                            if last_thought_emit
                                .is_none_or(|t| now.duration_since(t) >= std::time::Duration::from_millis(180))
                            {
                                if let Some(th) = crate::pc_stream_projector::extract_partial_json_string(
                                    &raw_stream_buf,
                                    "thought",
                                ) {
                                    let clean_th = th.value.trim();
                                    if clean_th.len() >= 8 && clean_th != last_thought_sent {
                                        last_thought_sent = clean_th.to_string();
                                        last_thought_emit = Some(now);
                                        self.set_agent_activity_connection(
                                            session_id,
                                            &chat_ctx.actor.id,
                                            Some(&chat_ctx.connection_id),
                                            &chat_ctx.actor.name,
                                            ParticipantActivity {
                                                status: ActivityStatus::Proposing,
                                                label: Some(truncate_label(clean_th, 46)),
                                                target_scope: target_scope.clone(),
                                            },
                                            Some(90_000),
                                        );
                                    }
                                }
                            }

                            if last_chat_emit
                                .is_none_or(|t| now.duration_since(t) >= std::time::Duration::from_millis(55))
                            {
                                let maybe_reply = crate::pc_stream_projector::extract_partial_json_string(
                                    &raw_stream_buf,
                                    "finishReply",
                                )
                                .or_else(|| {
                                    crate::pc_stream_projector::extract_partial_json_string(
                                        &raw_stream_buf,
                                        "reply",
                                    )
                                });
                                if let Some(rep) = maybe_reply {
                                    let clean_rep = rep.value.trim();
                                    if clean_rep.len() >= 6 && clean_rep != last_chat_delta_sent {
                                        last_chat_emit = Some(now);
                                        last_chat_delta_sent = clean_rep.to_string();
                                        let cur_rev = self
                                            .sessions
                                            .read()
                                            .get(session_id)
                                            .map(|s| s.rev)
                                            .unwrap_or(0);
                                        self.emit_ephemeral(
                                            session_id,
                                            "chat_delta",
                                            cur_rev,
                                            json!({
                                                "turnId": turn_id,
                                                "text": clean_rep,
                                                "streaming": true,
                                            }),
                                        );
                                    }
                                }
                            }

                            if last_pc_emit
                                .is_none_or(|t| now.duration_since(t) >= std::time::Duration::from_millis(45))
                            {
                                let projected = crate::pc_stream_projector::project_streaming_pc(
                                    &raw_stream_buf,
                                    default_pc_entry.as_deref(),
                                    |target_path| load_base(target_path, &mut base_file_cache),
                                );
                                if let Some(proj) = projected {
                                    if let Some(ref proj_path) = proj.path {
                                        if last_projected_by_path.get(proj_path).map(String::as_str)
                                            != Some(proj.pc_source.as_str())
                                        {
                                            last_pc_emit = Some(now);
                                            if let Ok(ack) = self.stream_pc_preview_chunk(
                                                session_id,
                                                proj_path,
                                                &proj.pc_source,
                                                chat_ctx.actor.clone(),
                                                &live_stream_id,
                                            ) {
                                                if !streamed_paths.iter().any(|p| p == proj_path) {
                                                    streamed_paths.push(proj_path.clone());
                                                }
                                                if ack.get("applied").and_then(Value::as_bool)
                                                    == Some(true)
                                                {
                                                    last_projected_by_path.insert(
                                                        proj_path.clone(),
                                                        proj.pc_source,
                                                    );
                                                    stream_preview_frames += 1;
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            };

            let abort_streamed_previews = |paths: &mut Vec<String>| {
                for sp in paths.drain(..) {
                    let _ = self.stream_pc_chunk_with_options(
                        session_id,
                        &sp,
                        "abort",
                        "",
                        chat_ctx.actor.clone(),
                        Some(&live_stream_id),
                        None,
                        false,
                    );
                }
            };

            if turn_cancelled.load(Ordering::SeqCst) || raw_text_opt.is_none() {
                abort_streamed_previews(&mut streamed_paths);
                final_reply = Some("Stopped — ready for your next direction.".to_string());
                break;
            }
            let raw_text = match raw_text_opt.unwrap() {
                Ok(v) => v,
                Err(e) => {
                    abort_streamed_previews(&mut streamed_paths);
                    self.remove_presence_connection(
                        session_id,
                        &chat_ctx.actor.id,
                        Some(&chat_ctx.connection_id),
                    );
                    if agent_steps.is_empty() {
                        return Err(e);
                    }
                    final_reply = Some(format!(
                        "Completed {} step(s), then paused because the model returned an error: {e}",
                        agent_steps.len()
                    ));
                    break;
                }
            };

            // --- FAST LANE COMMIT SEAM (single- or multi-block `@edit` / `@append` + raw ```pc) ---
            if let Some(fl) = crate::pc_stream_projector::parse_fast_lane_blocks(
                &raw_text,
                default_pc_entry.as_deref(),
            ) {
                let block_count = fl.blocks.len();
                let mut file_order: Vec<String> = Vec::new();
                let mut blocks_by_file: BTreeMap<String, Vec<&crate::pc_stream_projector::FastLaneBlock>> =
                    BTreeMap::new();
                for b in &fl.blocks {
                    let clean_rel = b
                        .path
                        .trim_start_matches('/')
                        .trim_start_matches("pc/")
                        .to_string();
                    if !blocks_by_file.contains_key(&clean_rel) {
                        file_order.push(clean_rel.clone());
                    }
                    blocks_by_file.entry(clean_rel).or_default().push(b);
                }

                let fl_res: Result<Value, String> = if !fl.all_complete
                    || fl.blocks.iter().any(|b| !b.code_complete || b.code.trim().is_empty())
                {
                    Err("One or more Fast Lane ```pc blocks were incomplete or empty.".to_string())
                } else {
                    // Phase 1: Apply all blocks per file first, then atomically validate the
                    // entire batch in a single overlaid `PcGraph` so cross-file mixed-media mounts
                    // (e.g. `@edit icon_lottie.pc` + `@edit app.pc` importing `./icon_lottie.pc`)
                    // succeed in ONE turn without false unresolved-import errors.
                    let mut candidate_files: Vec<(String, String)> = Vec::new();
                    let mut validation_err: Option<String> = None;

                    for clean_rel in &file_order {
                        let base_text: Option<String> = [
                            format!("pc/{clean_rel}"),
                            clean_rel.clone(),
                        ]
                        .iter()
                        .find_map(|cand| {
                            self.read_workspace_doc(session_id, cand)
                                .ok()
                                .flatten()
                                .and_then(|(_, b)| String::from_utf8(b).ok())
                        });
                        let file_blocks = &blocks_by_file[clean_rel];
                        match crate::pc_stream_projector::apply_fast_lane_blocks_to_source(
                            file_blocks,
                            base_text.as_deref(),
                            |src, comp| component_line_range_in_source(clean_rel, src, comp),
                        ) {
                            Err(e) => {
                                validation_err = Some(e);
                                break;
                            }
                            Ok(None) => {
                                validation_err =
                                    Some(format!("Fast Lane edit for `{clean_rel}` produced no content."));
                                break;
                            }
                            Ok(Some(final_source)) => {
                                candidate_files.push((clean_rel.clone(), final_source));
                            }
                        }
                    }

                    let verified_files = if validation_err.is_none() && !candidate_files.is_empty() {
                        match self.dry_run_verify_pc_batch(session_id, &candidate_files) {
                            Err(e) => {
                                validation_err = Some(e);
                                Vec::new()
                            }
                            Ok(check)
                                if check.get("ok").and_then(Value::as_bool) != Some(true) =>
                            {
                                validation_err = Some(format!(
                                    "Off-screen schema check failed: {}",
                                    check.get("diagnostics").cloned().unwrap_or(Value::Null)
                                ));
                                Vec::new()
                            }
                            Ok(_) => candidate_files,
                        }
                    } else {
                        Vec::new()
                    };

                    if let Some(err) = validation_err {
                        Err(err)
                    } else {
                        // Phase 2: All touched files verified — clear previews and commit!
                        if !streamed_paths.is_empty() {
                            streamed_paths.clear();
                            self.clear_streaming_preview(session_id, &live_stream_id);
                        }
                        let mut last_compact = serde_json::Map::new();
                        let mut commit_err: Option<String> = None;
                        for (clean_rel, final_source) in verified_files {
                            let write_args = json!({
                                "sessionId": session_id,
                                "path": clean_rel,
                                "content": final_source,
                                "label": format!("Chat: {}", truncate_label(prompt, 36)),
                            });
                            match Box::pin(crate::mcp::dispatch_session_tool(
                                self,
                                &chat_ctx,
                                "project_write_pc",
                                write_args,
                            ))
                            .await
                            {
                                Ok(reply) => {
                                    if !touched_pc.iter().any(|x| x == &clean_rel) {
                                        touched_pc.push(clean_rel.clone());
                                    }
                                    if let Value::Object(mut m) = reply.first_json() {
                                        m.remove("snapshot");
                                        last_compact = m;
                                    }
                                }
                                Err(e) => {
                                    commit_err = Some(e);
                                    break;
                                }
                            }
                        }
                        if let Some(err) = commit_err {
                            Err(err)
                        } else {
                            last_compact.insert("ok".to_string(), json!(true));
                            last_compact.insert("fastLane".to_string(), json!(true));
                            last_compact.insert("blocksCount".to_string(), json!(block_count));
                            last_compact.insert("files".to_string(), json!(file_order));
                            Ok(Value::Object(last_compact))
                        }
                    }
                };

                abort_streamed_previews(&mut streamed_paths);

                let (ok, result_val) = match fl_res {
                    Ok(v) => (true, v),
                    Err(e) => (false, json!({ "error": e })),
                };
                let thought_summary = if block_count == 1 {
                    format!("{:?} {}", fl.blocks[0].target, file_order[0])
                } else {
                    format!("{block_count} edits across {}", file_order.join(", "))
                };
                let step_record = json!({
                    "step": step_idx + 1,
                    "action": "fast_edit",
                    "tool": "fast_edit",
                    "thought": thought_summary,
                    "ok": ok,
                    "blocksCount": block_count,
                    "streamPreviewFrames": stream_preview_frames,
                    "result": result_val,
                });
                agent_steps.push(step_record.clone());
                let cur_rev = self
                    .sessions
                    .read()
                    .get(session_id)
                    .map(|s| s.rev)
                    .unwrap_or(0);
                self.emit(session_id, "agent_step", cur_rev, step_record);

                if ok {
                    let reply_str = if fl.reply.is_empty() {
                        format!("Updated {}.", file_order.iter().map(|f| format!("`{f}`")).collect::<Vec<_>>().join(", "))
                    } else {
                        fl.reply
                    };
                    self.emit_ephemeral(
                        session_id,
                        "chat_delta",
                        cur_rev,
                        json!({
                            "turnId": turn_id,
                            "text": reply_str,
                            "streaming": false,
                        }),
                    );
                    let mut late_steered = false;
                    while let Ok(note) = steer_rx.try_recv() {
                        steering_notes.push(note);
                        late_steered = true;
                    }
                    if (!late_steered && !has_doodles) || step_idx + 1 >= MAX_AGENT_STEPS {
                        final_reply = Some(reply_str);
                        break;
                    }
                    if let Ok((fresh_brief, _)) = self.brief_session(session_id, None, Some(5_000)) {
                        brief = fresh_brief;
                    }
                }
                continue;
            }

            let decision = match crate::designer::extract_json_value(&raw_text) {
                Ok(v) => v,
                Err(_) => {
                    // Plain natural-language answer without an edit or JSON wrapper — treat cleanly as done!
                    abort_streamed_previews(&mut streamed_paths);
                    let trimmed = raw_text.trim();
                    final_reply = Some(if trimmed.is_empty() {
                        "Done.".to_string()
                    } else {
                        trimmed.to_string()
                    });
                    break;
                }
            };

            let is_done = decision
                .get("done")
                .and_then(Value::as_bool)
                .unwrap_or(false)
                || decision
                    .get("action")
                    .and_then(Value::as_str)
                    .is_some_and(|a| a.eq_ignore_ascii_case("done"));

            if is_done {
                abort_streamed_previews(&mut streamed_paths);
                // If a mid-turn steering update arrived while the model was finalizing,
                // absorb it and take one more step instead of silently dropping it!
                let mut late_steered = false;
                while let Ok(note) = steer_rx.try_recv() {
                    steering_notes.push(note);
                    late_steered = true;
                }
                if late_steered && step_idx + 1 < MAX_AGENT_STEPS {
                    continue;
                }
                final_reply = decision
                    .get("reply")
                    .or_else(|| decision.get("message"))
                    .and_then(Value::as_str)
                    .map(str::to_string)
                    .or_else(|| Some("Done.".to_string()));
                if let Some(qrs) = decision.get("quickReplies") {
                    if let Ok(parsed) =
                        serde_json::from_value::<Vec<crate::dotproj::QuickReplyOption>>(qrs.clone())
                    {
                        quick_replies = parsed;
                    }
                }
                break;
            }

            let action = decision
                .get("action")
                .or_else(|| decision.get("tool"))
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim()
                .to_string();
            let mut args = decision
                .get("args")
                .or_else(|| decision.get("arguments"))
                .cloned()
                .unwrap_or_else(|| json!({}));
            let thought = decision
                .get("thought")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();

            if action.is_empty() {
                abort_streamed_previews(&mut streamed_paths);
                final_reply = decision
                    .get("reply")
                    .and_then(Value::as_str)
                    .map(str::to_string)
                    .or_else(|| Some("Finished reviewing the project.".to_string()));
                break;
            }

            // Map short legacy aliases onto canonical MCP tool names (ONE execution seam!).
            let canonical_tool = match action.as_str() {
                "pc_outline" | "dotwork_pc_outline" => "session_pc_outline",
                "pc_mutate" => "dotwork_pc_mutate",
                "pc_stream" => "dotwork_pc_stream",
                "select" => "session_select",
                "point" => "session_point",
                "read_code" => "dotwork_read_code",
                "write_code" => "dotwork_write_code",
                "paint_asset" | "dotwork_paint_asset" => "session_paint_asset",
                "provision_engine" => "dotwork_provision_engine",
                "craft_medium" => "dotwork_craft_medium",
                "simulate_input" => "session_simulate_input",
                "watch_motion" => "session_watch_motion",
                "propose_variations" => "session_propose_variations",
                other => other,
            };

            let activity_status = match canonical_tool {
                "session_pc_outline"
                | "dotwork_read_code"
                | "session_observe"
                | "session_simulate_input"
                | "session_watch_motion"
                | "room_thread_list" => ActivityStatus::Observing,
                "session_propose_variations" | "dotwork_pc_stream" | "dotwork_pc_mutate" => {
                    ActivityStatus::Proposing
                }
                _ => ActivityStatus::Thinking,
            };
            self.set_agent_activity_connection(
                session_id,
                &chat_ctx.actor.id,
                Some(&chat_ctx.connection_id),
                &chat_ctx.actor.name,
                ParticipantActivity {
                    status: activity_status,
                    label: Some(if thought.is_empty() {
                        format!("Running {canonical_tool}")
                    } else {
                        truncate_label(&thought, 42)
                    }),
                    target_scope: target_scope.clone(),
                },
                Some(90_000),
            );

            let mut mutated_doc = false;
            let mut one_shot_finish: Option<(String, Vec<crate::dotproj::QuickReplyOption>)> = None;
            let finish_reply_candidate = args
                .get("finishReply")
                .or_else(|| decision.get("finishReply"))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string);
            let finish_quick_replies: Vec<crate::dotproj::QuickReplyOption> = args
                .get("quickReplies")
                .or_else(|| decision.get("quickReplies"))
                .and_then(|v| serde_json::from_value(v.clone()).ok())
                .unwrap_or_default();

            let step_result: Result<(Value, Option<Vec<u8>>), String> = if canonical_tool == "set_patch" {
                match serde_json::from_value::<DesignerPatch>(args.clone()) {
                    Ok(patch) => {
                        let lbl = format!("Chat: {}", truncate_label(prompt, 36));
                        self.apply_designer_patch_with_label(
                            session_id,
                            &patch,
                            &lbl,
                            &chat_ctx.actor.id,
                        )
                        .map(|(rev, _, cp)| {
                            applied_patch = patch;
                            mutated_doc = true;
                            if cp.is_some() {
                                last_checkpoint_id = cp;
                            }
                            (json!({ "ok": true, "rev": rev }), None)
                        })
                    }
                    Err(e) => Err(format!("Invalid set_patch args: {e}")),
                }
            } else if canonical_tool == "project_write_pc" {
                let path = args
                    .get("path")
                    .and_then(Value::as_str)
                    .or_else(|| brief.get("pcEntry").and_then(Value::as_str))
                    .unwrap_or("scene.pc")
                    .to_string();
                let content = args
                    .get("content")
                    .and_then(Value::as_str)
                    .ok_or_else(|| "project_write_pc requires string `content`.".to_string());
                match content {
                    Err(e) => Err(e),
                    Ok(src) => match self.dry_run_verify_pc_text(session_id, &path, src) {
                        Err(e) => Err(e),
                        Ok(check) if check.get("ok").and_then(Value::as_bool) != Some(true) => {
                            Err(format!(
                                "Off-screen schema check failed for `{path}`: {}",
                                check.get("diagnostics").cloned().unwrap_or(Value::Null)
                            ))
                        }
                        Ok(_) => {
                            if !streamed_paths.is_empty() {
                                streamed_paths.clear();
                                self.clear_streaming_preview(session_id, &live_stream_id);
                            }
                            let mut write_args = args.clone();
                            if let Some(obj) = write_args.as_object_mut() {
                                obj.insert("sessionId".to_string(), json!(session_id));
                                obj.insert("path".to_string(), json!(path.clone()));
                            }
                            match Box::pin(crate::mcp::dispatch_session_tool(
                                self,
                                &chat_ctx,
                                "project_write_pc",
                                write_args,
                            ))
                            .await
                            {
                                Ok(reply) => {
                                    mutated_doc = true;
                                    if !touched_pc.iter().any(|x| x == &path) {
                                        touched_pc.push(path.clone());
                                    }
                                    let val = reply.first_json();
                                    let mut png = reply.first_png_bytes();
                                    let mut post_edit_captured = png.is_some();
                                    let can_one_shot =
                                        !has_doodles && finish_reply_candidate.is_some();
                                    if can_one_shot {
                                        if let Some(fr) = finish_reply_candidate.clone() {
                                            one_shot_finish =
                                                Some((fr, finish_quick_replies.clone()));
                                        }
                                    } else if png.is_none()
                                        && self.live_bridge.has_live_client(session_id)
                                        && !turn_cancelled.load(Ordering::SeqCst)
                                    {
                                        self.set_agent_activity_connection(
                                            session_id,
                                            &chat_ctx.actor.id,
                                            Some(&chat_ctx.connection_id),
                                            &chat_ctx.actor.name,
                                            ParticipantActivity {
                                                status: ActivityStatus::Observing,
                                                label: Some("Visually verifying live render…".to_string()),
                                                target_scope: target_scope.clone(),
                                            },
                                            Some(90_000),
                                        );
                                        // Allow the attached Studio tab to hot-reload & paint a few frames.
                                        let settle_cancelled = tokio::select! {
                                            _ = cancel_notify.notified() => true,
                                            _ = tokio::time::sleep(std::time::Duration::from_millis(850)) => false,
                                        };
                                        if !settle_cancelled && !turn_cancelled.load(Ordering::SeqCst) {
                                            let plan = crate::observe::CapturePlan::Single {
                                                at_secs: None,
                                                preview_patch: None,
                                                pc_overrides: BTreeMap::new(),
                                            };
                                            let cap_res = tokio::select! {
                                                _ = cancel_notify.notified() => None,
                                                r = self.capture_visual(session_id, &plan) => Some(r),
                                            };
                                            if let Some(Ok(cap)) = cap_res {
                                                if let Some(post_png) = cap.contact_sheet_png {
                                                    png = Some(post_png);
                                                    post_edit_captured = true;
                                                }
                                            }
                                        }
                                    }
                                    let mut compact = match val {
                                        Value::Object(mut m) => {
                                            m.remove("snapshot");
                                            m
                                        }
                                        _ => serde_json::Map::new(),
                                    };
                                    compact.insert("ok".to_string(), json!(true));
                                    compact.insert("published".to_string(), json!(true));
                                    compact.insert("postEditCapture".to_string(), json!(post_edit_captured));
                                    compact.insert(
                                        "nextStep".to_string(),
                                        if post_edit_captured {
                                            json!("Published live AND captured a fresh post-edit screenshot (attached as Image 2 alongside Image 1 BEFORE). Visually inspect Image 2: if it matches the request & doodles well, return {\"done\":true,\"reply\":\"...\"} confirming what you visually see in the updated canvas; if anything clearly missed the mark, make ONE concise refinement pass.")
                                        } else {
                                            json!("Published live! Return {\"done\":true,\"reply\":\"...\"} now.")
                                        },
                                    );
                                    Ok((Value::Object(compact), png))
                                }
                                Err(e) => Err(e),
                            }
                        }
                    },
                }
            } else if canonical_tool == "verify_pc_draft" {
                let path = args
                    .get("path")
                    .and_then(Value::as_str)
                    .or_else(|| brief.get("pcEntry").and_then(Value::as_str))
                    .unwrap_or("scene.pc");
                let content = args
                    .get("content")
                    .and_then(Value::as_str)
                    .ok_or_else(|| "verify_pc_draft requires string `content`.".to_string());
                content.and_then(|src| {
                    self.dry_run_verify_pc_text(session_id, path, src)
                        .map(|v| (v, None))
                })
            } else if canonical_tool == "report_progress" {
                let label = args
                    .get("label")
                    .and_then(Value::as_str)
                    .unwrap_or("Working…")
                    .to_string();
                let detail = args.get("detail").and_then(Value::as_str).map(str::to_string);
                let step_index = args.get("stepIndex").and_then(Value::as_u64).unwrap_or(step_idx as u64) as usize;
                let total_steps = args.get("totalSteps").and_then(Value::as_u64).unwrap_or(MAX_AGENT_STEPS as u64) as usize;
                let fraction = args
                    .get("fraction")
                    .and_then(Value::as_f64)
                    .unwrap_or_else(|| ((step_index + 1) as f64 / total_steps.max(1) as f64).clamp(0.0, 1.0));
                let target_id = brief
                    .get("target")
                    .and_then(Value::as_str)
                    .unwrap_or("engine")
                    .to_string();
                let style_label = args
                    .get("styleLabel")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                let cur_rev = self
                    .sessions
                    .read()
                    .get(session_id)
                    .map(|s| s.rev)
                    .unwrap_or(0);
                self.emit(
                    session_id,
                    "synthesis_progress",
                    cur_rev,
                    json!({
                        "runId": turn_id,
                        "targetId": target_id,
                        "styleId": "",
                        "styleLabel": style_label,
                        "stepIndex": step_index,
                        "totalSteps": total_steps,
                        "steps": [],
                        "label": label,
                        "detail": detail,
                        "fraction": fraction,
                    }),
                );
                Ok((json!({ "ok": true }), None))
            } else if canonical_tool == "ask_prompt" {
                let question = args
                    .get("question")
                    .and_then(Value::as_str)
                    .unwrap_or("Choose an option")
                    .to_string();
                let subtitle = args.get("subtitle").and_then(Value::as_str).map(str::to_string);
                let allow_custom = args.get("allowCustom").and_then(Value::as_bool).unwrap_or(false);
                let options: Vec<crate::room::PromptOption> = args
                    .get("options")
                    .and_then(Value::as_array)
                    .map(|arr| {
                        arr.iter()
                            .filter_map(|v| serde_json::from_value::<crate::room::PromptOption>(v.clone()).ok())
                            .collect()
                    })
                    .unwrap_or_default();
                let prompt_id = format!("prompt-{}-{}", turn_id, final_blocks.len() + 1);
                final_blocks.push(crate::room::MessageBlock::Prompt {
                    prompt_id: prompt_id.clone(),
                    kind: crate::room::PromptKind::SingleSelect,
                    question: question.clone(),
                    subtitle,
                    multi_select: false,
                    options,
                    slider: None,
                    allow_custom,
                    default_ids: Vec::new(),
                    answer: None,
                    superseded: false,
                });
                Ok((json!({ "ok": true, "promptId": prompt_id, "question": question }), None))
            } else if action == "patch_pc_text" {
                let raw_path = args
                    .get("path")
                    .and_then(Value::as_str)
                    .map(str::to_string)
                    .or_else(|| {
                        brief
                            .get("pcEntry")
                            .and_then(Value::as_str)
                            .map(str::to_string)
                    })
                    .unwrap_or_else(|| "index.pc".to_string());
                let label = args
                    .get("label")
                    .and_then(Value::as_str)
                    .unwrap_or("Patch Paperclip file")
                    .to_string();

                let mut hunks: Vec<(String, String)> = Vec::new();
                if let Some(arr) = args.get("patches").and_then(Value::as_array) {
                    for item in arr {
                        let o = item
                            .get("oldText")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_string();
                        let n = item
                            .get("newText")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_string();
                        if !o.is_empty() {
                            hunks.push((o, n));
                        }
                    }
                }
                if hunks.is_empty() {
                    let old_text = args
                        .get("oldText")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string();
                    let new_text = args
                        .get("newText")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string();
                    if !old_text.is_empty() {
                        hunks.push((old_text, new_text));
                    }
                }

                if hunks.is_empty() {
                    Err("patch_pc_text requires non-empty \"oldText\" or \"patches\" array".to_string())
                } else {
                    let clean_rel = raw_path
                        .trim_start_matches('/')
                        .trim_start_matches("pc/")
                        .to_string();
                    let candidates = [
                        format!("pc/{clean_rel}"),
                        raw_path.clone(),
                        clean_rel.clone(),
                    ];
                    let mut found_text: Option<String> = None;
                    for cand in &candidates {
                        if let Ok(Some((_, bytes))) = self.read_workspace_doc(session_id, cand) {
                            if let Ok(text) = String::from_utf8(bytes) {
                                found_text = Some(text);
                                break;
                            }
                        }
                    }
                    match found_text {
                        None => Err(format!(
                            "Could not find Paperclip file \"{raw_path}\" in session workspace. Call dotwork_workspace_docs to list exact paths."
                        )),
                        Some(full_text) => {
                            let scope_component = args
                                .get("component")
                                .and_then(Value::as_str)
                                .map(str::to_string)
                                .or_else(|| {
                                    brief
                                        .pointer("/focus/selectedLayerMeta/ownerComponentName")
                                        .and_then(Value::as_str)
                                        .map(str::to_string)
                                });
                            let mut working = full_text;
                            let mut hunk_err: Option<String> = None;
                            for (idx, (old_text, new_text)) in hunks.iter().enumerate() {
                                let match_count = working.matches(old_text.as_str()).count();
                                if match_count == 0 {
                                    hunk_err = Some(format!(
                                        "patch #{} oldText was not found verbatim in \"{raw_path}\". Call dotwork_pc_read_component or dotwork_workspace_read to copy exact indentation/lines.",
                                        idx + 1
                                    ));
                                    break;
                                }
                                if match_count > 1 {
                                    // Smart disambiguation: if the user/agent is scoped to a
                                    // specific component and `oldText` appears uniquely inside
                                    // that component's source span, apply it cleanly there!
                                    let mut scoped_applied = false;
                                    if let Some(ref comp_name) = scope_component {
                                        if let Ok(slice) =
                                            self.pc_read_component(session_id, &clean_rel, comp_name)
                                        {
                                            if slice.source.matches(old_text.as_str()).count() == 1
                                                && working.matches(slice.source.as_str()).count() == 1
                                            {
                                                let patched_slice = slice.source.replacen(
                                                    old_text.as_str(),
                                                    new_text.as_str(),
                                                    1,
                                                );
                                                working = working.replacen(
                                                    slice.source.as_str(),
                                                    &patched_slice,
                                                    1,
                                                );
                                                scoped_applied = true;
                                            }
                                        }
                                    }
                                    if !scoped_applied {
                                        hunk_err = Some(format!(
                                            "patch #{} oldText matched {match_count} locations in \"{raw_path}\"; include a couple more surrounding lines so the match is unique.",
                                            idx + 1
                                        ));
                                        break;
                                    }
                                } else {
                                    working = working.replacen(old_text.as_str(), new_text.as_str(), 1);
                                }
                            }
                            if let Some(err_msg) = hunk_err {
                                Err(err_msg)
                            } else {
                                match self.dry_run_verify_pc_text(session_id, &clean_rel, &working) {
                                    Err(e) => Err(e),
                                    Ok(check)
                                        if check.get("ok").and_then(Value::as_bool) != Some(true) =>
                                    {
                                        Err(format!(
                                            "Off-screen schema check failed for `{clean_rel}`: {}",
                                            check.get("diagnostics").cloned().unwrap_or(Value::Null)
                                        ))
                                    }
                                    Ok(_) => {
                                        if !streamed_paths.is_empty() {
                                            streamed_paths.clear();
                                            self.clear_streaming_preview(session_id, &live_stream_id);
                                        }
                                        let write_args = json!({
                                            "sessionId": session_id,
                                            "path": clean_rel,
                                            "content": working,
                                            "label": label,
                                        });
                                        match Box::pin(crate::mcp::dispatch_session_tool(
                                            self,
                                            &chat_ctx,
                                            "project_write_pc",
                                            write_args,
                                        ))
                                        .await
                                        {
                                            Ok(reply) => {
                                                let val = reply.first_json();
                                                let png = reply.first_png_bytes();
                                                mutated_doc = true;
                                                if !touched_pc.iter().any(|x| x == &clean_rel) {
                                                    touched_pc.push(clean_rel);
                                                }
                                                if !has_doodles {
                                                    if let Some(fr) = finish_reply_candidate.clone()
                                                    {
                                                        one_shot_finish = Some((
                                                            fr,
                                                            finish_quick_replies.clone(),
                                                        ));
                                                    }
                                                }
                                                let compact_val = if let Some(obj) = val.as_object() {
                                                    let mut trimmed = obj.clone();
                                                    trimmed.remove("snapshot");
                                                    Value::Object(trimmed)
                                                } else {
                                                    val
                                                };
                                                Ok((compact_val, png))
                                            }
                                            Err(e) => Err(e),
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            } else {
                if let Some(obj) = args.as_object_mut() {
                    obj.entry("sessionId".to_string())
                        .or_insert_with(|| json!(session_id));
                    if (canonical_tool == "dotwork_pc_mutate" || canonical_tool == "dotwork_pc_stream")
                        && !obj.contains_key("path")
                    {
                        let fallback_path = brief
                            .get("pcEntry")
                            .and_then(Value::as_str)
                            .unwrap_or("brushwork.pc");
                        obj.insert("path".to_string(), json!(fallback_path));
                    }
                }
                match Box::pin(crate::mcp::dispatch_session_tool(
                    self,
                    &chat_ctx,
                    canonical_tool,
                    args.clone(),
                ))
                .await
                {
                    Ok(reply) => {
                        let val = reply.first_json();
                        let png = reply.first_png_bytes();
                        if matches!(
                            canonical_tool,
                            "dotwork_pc_mutate"
                                | "dotwork_pc_stream"
                                | "project_write_pc"
                                | "dotwork_paint_asset"
                                | "dotwork_provision_engine"
                                | "dotwork_craft_medium"
                        ) {
                            mutated_doc = true;
                            if let Some(p) = args.get("path").and_then(Value::as_str) {
                                if !touched_pc.iter().any(|x| x == p) {
                                    touched_pc.push(p.to_string());
                                }
                            }
                        }
                        // Compact large snapshot payloads before feeding back to LLM history.
                        let compact_val = if let Some(obj) = val.as_object() {
                            let mut trimmed = obj.clone();
                            trimmed.remove("snapshot");
                            Value::Object(trimmed)
                        } else {
                            val
                        };
                        Ok((compact_val, png))
                    }
                    Err(e) => {
                        if canonical_tool == "dotwork_pc_mutate" && e.contains("Invalid dotwork_pc_mutate") {
                            Err(format!(
                                "{e}. Hint: use Expr tags \"str\"/\"raw\"/\"number\"/\"hexColor\"/\"bool\" and ops like {{\"op\":\"setElementStyleDecl\",\"elementId\":\"...\",\"property\":\"...\",\"value\":{{\"kind\":\"str\",\"value\":\"...\"}}}}, OR use \"patch_pc_text\" for multi-line / variant / blend time motion edits."
                            ))
                        } else {
                            Err(e)
                        }
                    }
                }
            };

            // If we opened an ephemeral live-stream preview during this step and the commit did
            // not consume it (e.g. off-screen validation failed), abort cleanly back to baseline!
            abort_streamed_previews(&mut streamed_paths);

            let (ok, result_val) = match step_result {
                Ok((val, maybe_png)) => {
                    if let Some(png) = maybe_png {
                        current_images.truncate(1);
                        current_images.push(crate::designer::VisionImageInput {
                            mime_type: "image/png".to_string(),
                            data_base64: B64.encode(png),
                        });
                    }
                    if mutated_doc && one_shot_finish.is_none() {
                        if let Ok((fresh_brief, _)) = self.brief_session(session_id, None, Some(5_000)) {
                            brief = fresh_brief;
                        }
                    }
                    (true, val)
                }
                Err(e) => (false, json!({ "error": e })),
            };

            let step_record = json!({
                "step": step_idx + 1,
                "action": action,
                "tool": canonical_tool,
                "thought": thought,
                "ok": ok,
                "streamPreviewFrames": stream_preview_frames,
                "result": result_val,
            });
            agent_steps.push(step_record.clone());

            let cur_rev = self
                .sessions
                .read()
                .get(session_id)
                .map(|s| s.rev)
                .unwrap_or(0);
            self.emit(session_id, "agent_step", cur_rev, step_record);

            if let Some((reply_str, qrs)) = one_shot_finish {
                let mut late_steered = false;
                while let Ok(note) = steer_rx.try_recv() {
                    steering_notes.push(note);
                    late_steered = true;
                }
                if !late_steered || step_idx + 1 >= MAX_AGENT_STEPS {
                    final_reply = Some(reply_str);
                    if !qrs.is_empty() {
                        quick_replies = qrs;
                    }
                    break;
                }
                // Late steering arrived while finishing: refresh brief before taking one more step.
                if let Ok((fresh_brief, _)) = self.brief_session(session_id, None, Some(5_000)) {
                    brief = fresh_brief;
                }
            }
        }

        self.remove_presence_connection(
            session_id,
            &chat_ctx.actor.id,
            Some(&chat_ctx.connection_id),
        );

        let reply = final_reply.unwrap_or_else(|| {
            if agent_steps.is_empty() {
                "Reviewed the project.".to_string()
            } else {
                format!("Completed {} step(s) on the project.", agent_steps.len())
            }
        });
        let (rev, snap) = self.snapshot(session_id)?;

        // Persist assistant reply (with any structured Prompt/Doodle/Gallery blocks) into the originating Room thread.
        let _ = self.post_room_message_with_blocks(
            session_id,
            active_thread_id,
            chat_ctx.actor.clone(),
            reply.clone(),
            None,
            last_checkpoint_id.clone(),
            touched_pc,
            quick_replies.clone(),
            final_blocks,
        );

        self.emit(
            session_id,
            "designer_turn",
            rev,
            json!({
                "threadId": active_thread_id,
                "provider": caps.provider,
                "model": caps.model,
                "reply": reply,
                "patch": applied_patch,
                "resynthesized": false,
                "checkpointId": last_checkpoint_id,
                "quickReplies": quick_replies,
                "agentSteps": agent_steps,
            }),
        );

        Ok((
            ChatTurnOutcome {
                provider: caps.provider,
                model: caps.model,
                reply,
                patch: applied_patch,
                resynthesized: false,
                style_id: None,
                engine: current_engine,
                render_module_id: snap
                    .get("renderModuleId")
                    .and_then(Value::as_str)
                    .map(str::to_string),
                checkpoint_id: last_checkpoint_id,
                quick_replies,
                agent_steps,
            },
            snap,
        ))
    }

    fn apply_designer_patch_with_label(
        &self,
        session_id: &str,
        patch: &DesignerPatch,
        label: &str,
        author: &str,
    ) -> Result<(u64, Value, Option<String>), String> {
        let mut guard = self.sessions.write();
        let s = guard
            .get_mut(session_id)
            .ok_or_else(|| format!("Session \"{session_id}\" not found."))?;
        let locked_params = s.focus.locked_params.clone();
        let filtered_params: Map<String, Value> = patch
            .set_params
            .iter()
            .filter(|(k, _)| !is_param_locked(k, &locked_params))
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        let mutated = !filtered_params.is_empty()
            || !patch.set_roles.is_empty()
            || patch.set_scene.is_some()
            || patch.fire_cue.is_some();
        let mut cp_id = None;
        if mutated {
            if let Ok(d) = s.active_design_mut() {
                for (k, v) in &filtered_params {
                    d.params.insert(k.clone(), v.clone());
                }
                for (k, hex) in &patch.set_roles {
                    d.roles.insert(k.clone(), hex.clone());
                }
                if let Some(ref sc) = patch.set_scene {
                    d.scene = Some(sc.clone());
                    d.active_trigger = Some(sc.clone());
                }
                if let Some(ref cue) = patch.fire_cue {
                    d.active_trigger = Some(cue.clone());
                }
            }
            let mut tx = WorkspaceTransaction::new(author, "ai", label);
            tx.style_id = s.last_style_id.clone();
            tx.next_meta = Some(s.capture_meta());
            let commit = s.workspace.commit(tx)?;
            s.rev = commit.rev;
            cp_id = commit.checkpoint_id;
        }
        Ok((s.rev, s.snapshot_json(), cp_id))
    }

    pub async fn run_vision(
        &self,
        session_id: &str,
        op: VisionOp,
        image_bytes: &[u8],
        slot_id: Option<&str>,
    ) -> Result<VisionResult, String> {
        let result = self.vision.run(op, image_bytes).await?;

        let rev = {
            let mut guard = self.sessions.write();
            if let Some(s) = guard.get_mut(session_id) {
                let mut tx = WorkspaceTransaction::new("vision", "ai", "Vision lift");
                tx.record_history = false;
                if let Some(ref cutout) = result.cutout_png {
                    let hash = sha256_hex(cutout);
                    tx.ops.push(DocOp::PutBlob {
                        path: format!("assets/cutout-{}.png", &hash[..12]),
                        bytes: cutout.clone(),
                        media_type: Some("image/png".to_string()),
                        retention: Some(RetentionPolicy::Derived),
                    });
                    if let Ok(d) = s.active_design_mut() {
                        let target_slot = slot_id.filter(|id| !id.is_empty()).unwrap_or("source");
                        d.slot_assets
                            .insert(target_slot.to_string(), ("image/png".to_string(), cutout.clone()));
                    }
                }
                if let Some(ref mask) = result.mask_png {
                    let hash = sha256_hex(mask);
                    tx.ops.push(DocOp::PutBlob {
                        path: format!("assets/mask-{}.png", &hash[..12]),
                        bytes: mask.clone(),
                        media_type: Some("image/png".to_string()),
                        retention: Some(RetentionPolicy::Derived),
                    });
                    if let Ok(d) = s.active_design_mut() {
                        d.slot_assets
                            .insert("mask".to_string(), ("image/png".to_string(), mask.clone()));
                    }
                }
                if let Ok(c) = s.workspace.commit(tx) {
                    s.rev = c.rev;
                }
                Some(s.rev)
            } else {
                None
            }
        };

        if let Some(rev) = rev {
            self.emit(
                session_id,
                "vision_completed",
                rev,
                json!({ "provider": result.provider, "slotId": slot_id, "layers": result.layers.len() }),
            );
        }
        Ok(result)
    }
}

