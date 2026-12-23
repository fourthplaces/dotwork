use super::super::*;

impl SessionStore {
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
            let mut guard = self.write_session(session_id)?;
            let s = &mut *guard;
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
            let commit = s.commit_workspace_preserving_provenance(tx)?;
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
}
