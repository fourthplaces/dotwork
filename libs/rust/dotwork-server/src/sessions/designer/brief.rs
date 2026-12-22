use super::super::*;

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
            let engine_files = self
                .try_read_session(session_id)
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
}
