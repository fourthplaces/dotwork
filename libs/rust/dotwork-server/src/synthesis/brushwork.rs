//! Brushwork Engine's own Living Illustration synthesis flywheel.
//!
//! Completely self-contained inside the Brushwork engine adapter:
//! - Advertises Brushwork's style options (`brushwork-painting`, `brushwork-storyboard`, `brushwork-abstract`).
//! - Calls generic `SynthesisHost` capabilities (`ai_vision_json`, `vision`, `report_progress`).
//! - Interprets dropped illustrations into the best lively Brushwork representation:
//!   1. **Architectural Skylines & Cityscapes** -> separates drifting pastel sky wash, detects
//!      each individual skyscraper/building silhouette (guided by Vision LLM when available +
//!      local CV roofline/edge segmentation), extrudes **every building into a true 3D `(x, y, z)`
//!      volumetric Brushwork particle entity** (painted watercolor front face + sunlit/shaded 3D
//!      side walls + 3D roof cap + back depth ribs) at staggered parallax depths inside a unified
//!      3D-orbiting diorama with swaying foreground watercolor foliage!
//!   2. **Winged Creatures / Organic Subjects** -> lifts via CoreML Vision, tags anatomical parts
//!      (`body`, `left_wing`, `right_wing`), and rigs 3D hinged `Bone` + nested `Joint` chains!
//!   3. **General Artworks / Storyboards / 3D Sculptures** -> depth-layered painterly scenes or
//!      parametric 3D particle sculptures.

use std::collections::BTreeMap;
use std::path::Path;

use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine as _;
use image::imageops::FilterType;
use image::{DynamicImage, GenericImageView, RgbaImage};
use serde_json::{json, Map, Value};

use crate::designer::VisionImageInput;
use crate::dotproj::{DerivedArtifact, PcEntrypoint, ProjectSourceItem, QuickReplyOption};
use crate::ingest::{
    encode_framed_thumbnail, encode_framed_thumbnail_on_bg, extract_foreground_palette_from_bytes,
    extract_palette_from_image, image_to_brushwork_layers_with_cutout, merged_project_palette,
    StyleOption, SynthesizedOutput,
};
use crate::vision::VisionOp;

use super::{
    collect_visual_sources, init_theme_pc, DerivedFileUpdate, EngineSynthesisFuture,
    EngineSynthesisResult, EngineSynthesizer, SynthesisHost, SynthesisProgress, SynthesisRequest,
};

#[derive(Debug, Clone)]
struct ArtDirectionHints {
    bg: Option<String>,
    motion_scale: f32,
    extrusion_scale: f32,
    mood_label: Option<String>,
}

impl ArtDirectionHints {
    fn parse(direction: Option<&str>) -> Self {
        let mut h = Self {
            bg: None,
            motion_scale: 1.0,
            extrusion_scale: 1.0,
            mood_label: None,
        };
        let Some(raw) = direction.map(str::trim).filter(|s| !s.is_empty()) else {
            return h;
        };
        let lower = raw.to_ascii_lowercase();
        if lower.contains("night")
            || lower.contains("midnight")
            || lower.contains("nocturne")
            || lower.contains("noir")
            || lower.contains("dark")
            || lower.contains("neon")
        {
            h.bg = Some("#0b1020".to_string());
            h.mood_label = Some("nocturne".to_string());
        } else if lower.contains("twilight")
            || lower.contains("dusk")
            || lower.contains("violet")
            || lower.contains("purple")
        {
            h.bg = Some("#1b162c".to_string());
            h.mood_label = Some("twilight".to_string());
        } else if lower.contains("sunset")
            || lower.contains("golden")
            || lower.contains("amber")
            || lower.contains("sunrise")
            || lower.contains("warm")
        {
            h.bg = Some("#f6e5d0".to_string());
            h.mood_label = Some("golden hour".to_string());
        } else if lower.contains("paper")
            || lower.contains("bright")
            || lower.contains("daylight")
            || lower.contains("clean")
        {
            h.bg = Some("#f8f7f3".to_string());
            h.mood_label = Some("bright paper".to_string());
        }

        if lower.contains("calm")
            || lower.contains("still")
            || lower.contains("gentle")
            || lower.contains("slow")
            || lower.contains("serene")
            || lower.contains("meditative")
        {
            h.motion_scale = 0.5;
        } else if lower.contains("dramatic")
            || lower.contains("fast")
            || lower.contains("windy")
            || lower.contains("storm")
            || lower.contains("energetic")
            || lower.contains("vivid")
        {
            h.motion_scale = 1.65;
        }

        if lower.contains("deep")
            || lower.contains("tall")
            || lower.contains("dramatic")
            || lower.contains("extrud")
            || lower.contains("3d")
            || lower.contains("sculpt")
        {
            h.extrusion_scale = 1.38;
        } else if lower.contains("flat") || lower.contains("subtle") || lower.contains("minimal") {
            h.extrusion_scale = 0.68;
        }
        h
    }
}

pub struct BrushworkSynthesizer;

impl EngineSynthesizer for BrushworkSynthesizer {
    fn target_id(&self) -> &str {
        "dotwork/brushwork"
    }

    fn describe_pipeline(&self, sources: &[ProjectSourceItem]) -> super::EnginePipelineSpec {
        let styles = self
            .suggest_styles(sources)
            .into_iter()
            .map(|o| super::PipelineStyleSpec {
                id: o.id,
                label: o.label,
                description: o.description,
                recommended: o.recommended,
                badge: if o.badge.is_empty() { None } else { Some(o.badge) },
            })
            .collect();
        super::EnginePipelineSpec {
            target_id: "dotwork/brushwork".to_string(),
            label: "Brushwork Living Illustration".to_string(),
            description: Some(
                "Multi-stage painterly storytelling pipeline: doodle & motion arrows -> illustration -> CoreML/Qwen layer slicing -> 3D/2.5D interpretation -> private polish -> live 60fps canvas."
                    .to_string(),
            ),
            kind: "builtin".to_string(),
            platforms: vec![
                "web".to_string(),
                "ios".to_string(),
                "android".to_string(),
                "macos".to_string(),
            ],
            intent_tags: vec![
                "painterly".to_string(),
                "brushwork".to_string(),
                "watercolor".to_string(),
                "gouache".to_string(),
                "ink".to_string(),
                "illustration".to_string(),
                "storybook".to_string(),
                "living-painting".to_string(),
                "sliced-layers".to_string(),
            ],
            doodle_semantics: Some(
                "Freehand strokes define the silhouette, composition, and regions to paint; motion arrows map to wind direction, parallax drift, and animated layer flow."
                    .to_string(),
            ),
            clarifiers: vec![super::PipelineClarifierSpec {
                id: "brushwork-style".to_string(),
                when: Some("when painting style or motion mood is unspecified".to_string()),
                question: "What painterly feel should this have?".to_string(),
                options: vec![
                    "Soft watercolor & ink".to_string(),
                    "Rich gouache & brushwork".to_string(),
                    "Crisp editorial woodblock".to_string(),
                ],
            }],
            supports_doodle_input: true,
            supports_motion_arrows: true,
            supports_layer_slicing: true,
            supports_private_drafts: true,
            styles,
            stages: vec![
                super::PipelineStageSpec {
                    id: "read-doodle".to_string(),
                    label: "Reading Doodle & Motion Arrows".to_string(),
                    description: Some("Inspect sketch silhouette, flow arrows, and reference palette.".to_string()),
                    host_capability: None,
                    private: false,
                },
                super::PipelineStageSpec {
                    id: "illustrate".to_string(),
                    label: "Generating Painted Illustration".to_string(),
                    description: Some("Render full-color illustration studies conditioned on the doodle.".to_string()),
                    host_capability: Some("ai_image".to_string()),
                    private: false,
                },
                super::PipelineStageSpec {
                    id: "slice-layers".to_string(),
                    label: "Slicing Layers (CoreML / Qwen)".to_string(),
                    description: Some("Decompose illustration into clean foreground, subject, sky, and atmospheric slices.".to_string()),
                    host_capability: Some("vision".to_string()),
                    private: false,
                },
                super::PipelineStageSpec {
                    id: "interpret-scene".to_string(),
                    label: "Interpreting Shapes, Depth & Motion".to_string(),
                    description: Some("Map sliced layers and motion arrows into Brushwork depth planes, dot density, and wind springs.".to_string()),
                    host_capability: Some("ai_json".to_string()),
                    private: false,
                },
                super::PipelineStageSpec {
                    id: "private-polish".to_string(),
                    label: "Private Self-Critique Polish".to_string(),
                    description: Some("Refine balance, contrast, and brushwork in private draft staging before landing live.".to_string()),
                    host_capability: Some("draft_staging".to_string()),
                    private: true,
                },
                super::PipelineStageSpec {
                    id: "publish".to_string(),
                    label: "Streaming to Live Canvas".to_string(),
                    description: Some("Commit polished `.pc` scene and layer assets atomically with 1-click Undo.".to_string()),
                    host_capability: None,
                    private: false,
                },
            ],
            prompt_guide: Some(
                "Ask a compact clarifying prompt (style, fidelity, 2.5D/3D depth) before expensive illustration/slicing, stage private polish drafts, and map motion arrows to wind/flow curves."
                    .to_string(),
            ),
        }
    }

    fn suggest_styles(&self, sources: &[ProjectSourceItem]) -> Vec<StyleOption> {
        let visual_count = sources
            .iter()
            .filter(|s| {
                (s.media_type.starts_with("image/") && s.media_type != "image/svg+xml")
                    || s.media_type.starts_with("video/")
                    || s.media_type == "application/pdf"
            })
            .count();

        let mut opts = Vec::new();
        if visual_count >= 2 {
            opts.push(StyleOption {
                id: "brushwork-storyboard".to_string(),
                label: "Brushwork Storyboard".to_string(),
                target: "dotwork/brushwork".to_string(),
                badge: "3D Story".to_string(),
                description: format!(
                    "Turn all {visual_count} visual sources into a multi-scene 3D painterly Brushwork story with wind transitions."
                ),
                recommended: true,
                preview_kind: Some("filmstrip".to_string()),
            });
        }

        if visual_count >= 1 {
            opts.push(StyleOption {
                id: "brushwork-painting".to_string(),
                label: "Painterly Brushwork".to_string(),
                target: "dotwork/brushwork".to_string(),
                badge: "3D Living Art".to_string(),
                description:
                    "Decompose your artwork into living 3D volumetric buildings, depth-layered washes, or bone-rigged subjects."
                        .to_string(),
                recommended: visual_count == 1,
                preview_kind: Some("hero-image".to_string()),
            });
        }

        opts.push(StyleOption {
            id: "brushwork-abstract".to_string(),
            label: "3D Particle Sculpture".to_string(),
            target: "dotwork/brushwork".to_string(),
            badge: "3D Particles".to_string(),
            description:
                "Compose an atmospheric 3D spiral galaxy & wind vortex themed directly from your extracted palette."
                    .to_string(),
            recommended: visual_count == 0,
            preview_kind: Some("particles".to_string()),
        });

        opts
    }

    fn owns_style(&self, style_id: &str) -> bool {
        matches!(
            style_id,
            "brushwork-painting" | "brushwork-storyboard" | "brushwork-abstract"
        )
    }

    fn synthesize<'a>(
        &'a self,
        req: &'a SynthesisRequest,
        host: &'a dyn SynthesisHost,
    ) -> EngineSynthesisFuture<'a> {
        Box::pin(async move {
            if req.style_id == "brushwork-abstract" {
                return synthesize_abstract(req, host);
            }

            let visuals = collect_visual_sources(&req.sources, &req.sources_files);
            if visuals.is_empty() {
                return synthesize_abstract(req, host);
            }

            let style_label = if req.style_id == "brushwork-storyboard" {
                "Brushwork Storyboard"
            } else {
                "Painterly Brushwork"
            };
            let steps = vec![
                "Analyzing artistic composition & depth".to_string(),
                "Lifting layers & building 3D volumes".to_string(),
                "Authoring theme.pc & brushwork.pc".to_string(),
                "Launching Brushwork 3D stage".to_string(),
            ];
            let emit = |step_index: usize, fraction: f32, detail: Option<String>, preview: Option<String>| {
                host.report_progress(SynthesisProgress {
                    run_id: req.run_id.clone(),
                    target_id: "dotwork/brushwork".to_string(),
                    style_id: req.style_id.clone(),
                    style_label: style_label.to_string(),
                    step_index,
                    total_steps: steps.len(),
                    steps: steps.clone(),
                    label: steps.get(step_index).cloned().unwrap_or_default(),
                    detail,
                    fraction,
                    preview_data_url: preview,
                });
            };

            emit(
                0,
                0.10,
                Some("Inspecting silhouette, color washes, and spatial depth".to_string()),
                None,
            );

            let multi = req.style_id == "brushwork-storyboard" && visuals.len() > 1;
            let mut derived_updates = Vec::new();
            let mut illustrated_by_source: BTreeMap<String, Vec<u8>> = BTreeMap::new();
            let mut cutout_by_source: BTreeMap<String, Vec<u8>> = BTreeMap::new();
            let mut refined_sources = req.sources.clone();
            let mut sketch_feeling_note: Option<String> = None;
            let mut sketch_plan_opt: Option<SketchArtPlan> = None;
            let mut is_rough_sketch = false;
            let mut sketch_used_ai_image = false;
            let mut sketch_minimal_ink_requested = false;

            if !multi {
                if let Some((src, bytes)) = visuals.first() {
                    if let Ok(img) = image::load_from_memory(bytes) {
                        // Rough doodle / sketch path: detect monochrome linework on light paper,
                        // let the LLM judge the best interpretation (reimagine stick-figure staging
                        // vs dress up a character drawing), paint it, and offer style follow-up options!
                        if detect_rough_sketch(&img) {
                            is_rough_sketch = true;
                            let hints = ArtDirectionHints::parse(req.art_direction.as_deref());
                            let minimal_ink = req
                                .art_direction
                                .as_deref()
                                .is_some_and(direction_requests_minimal_ink);
                            sketch_minimal_ink_requested = minimal_ink;

                            let sketch_plan = if minimal_ink {
                                None
                            } else {
                                emit(
                                    0,
                                    0.16,
                                    Some("Reading your sketch & deciding how best to illustrate it".to_string()),
                                    None,
                                );
                                try_infer_sketch_art_plan(
                                    host,
                                    src,
                                    bytes,
                                    req.art_direction.as_deref(),
                                )
                                .await
                            };
                            let feeling_label = sketch_plan
                                .as_ref()
                                .map(|p| p.feeling.clone())
                                .or_else(|| req.art_direction.clone())
                                .unwrap_or_else(|| "warm whimsical storybook gouache".to_string());
                            sketch_feeling_note = Some(feeling_label.clone());
                            sketch_plan_opt = sketch_plan.clone();

                            emit(
                                1,
                                0.30,
                                Some(if minimal_ink {
                                    "Preserving your original ink lines on warm textured paper".to_string()
                                } else {
                                    format!("Illustrating sketch ({feeling_label}) before painting Brushwork")
                                }),
                                None,
                            );

                            let mut prompt = sketch_plan
                                .as_ref()
                                .map(|p| p.illustration_prompt.clone())
                                .unwrap_or_else(|| default_sketch_illustration_prompt(&feeling_label));
                            if sketch_plan
                                .as_ref()
                                .and_then(|p| p.motion.as_ref())
                                .is_some_and(|m| m.has_diagram_arrows)
                            {
                                prompt.push_str(
                                    " Omit all hand-drawn motion arrows, dotted trajectories, panel dividers, and handwritten labels from the painted artwork; express that movement organically through posture, wind-blown elements, and atmosphere."
                                );
                            }

                            let sketch_b64 = B64.encode(bytes);
                            let mime = if src.media_type.starts_with("image/") {
                                src.media_type.clone()
                            } else {
                                "image/png".to_string()
                            };
                            let ref_img = VisionImageInput {
                                mime_type: mime,
                                data_base64: sketch_b64,
                            };

                            let (ill_png, used_ai_image) = if minimal_ink {
                                (render_clean_ink_sketch_locally(&img, &hints), false)
                            } else {
                                match host.ai_generate_image(&prompt, &[ref_img]).await {
                                    Ok(raw_img) => {
                                        let normalized = image::load_from_memory(&raw_img)
                                            .ok()
                                            .and_then(|decoded| encode_rgba_png(&decoded.to_rgba8()))
                                            .unwrap_or(raw_img);
                                        (normalized, true)
                                    }
                                    Err(_) => {
                                        // Offline fallback: calligraphic ink + gentle cohesive watercolor wash
                                        (render_clean_ink_sketch_locally(&img, &hints), false)
                                    }
                                }
                            };
                            sketch_used_ai_image = used_ai_image;

                            let dims = image::load_from_memory(&ill_png)
                                .ok()
                                .map(|i| (i.width(), i.height()));
                            let ill_pal = if used_ai_image {
                                image::load_from_memory(&ill_png)
                                    .ok()
                                    .map(|i| extract_palette_from_image(&i, 7))
                                    .unwrap_or_default()
                            } else {
                                extract_foreground_palette_from_bytes(&ill_png, 7)
                            };
                            if !ill_pal.is_empty() {
                                if let Some(s) = refined_sources.iter_mut().find(|x| x.id == src.id) {
                                    s.palette = ill_pal.clone();
                                }
                            }
                            let preview_url = format!("data:image/png;base64,{}", B64.encode(&ill_png));
                            emit(
                                1,
                                0.46,
                                Some(if used_ai_image {
                                    format!("Painted illustration ({feeling_label}) — lifting & rigging Brushwork")
                                } else {
                                    "Lifted ink & soft watercolor wash — preparing warm paper stage".to_string()
                                }),
                                Some(preview_url),
                            );
                            let ill_rel = format!("derived/{}-illustrated.png", src.id);
                            derived_updates.push(DerivedFileUpdate {
                                source_id: src.id.clone(),
                                artifact: DerivedArtifact {
                                    kind: "illustration".to_string(),
                                    path: ill_rel,
                                    media_type: "image/png".to_string(),
                                    width: dims.map(|d| d.0),
                                    height: dims.map(|d| d.1),
                                },
                                bytes: ill_png.clone(),
                                refined_palette: if ill_pal.is_empty() { None } else { Some(ill_pal) },
                            });
                            illustrated_by_source.insert(src.id.clone(), ill_png.clone());
                            if !used_ai_image || image_has_transparent_exterior(&ill_png) {
                                // Already has a clean transparent alpha cutout (from offline ink-and-wash
                                // or local agent SVG rasterization) — skip redundant CoreML cutout so
                                // delicate sparkles, beads, and thin lines stay 100% intact.
                                cutout_by_source.insert(src.id.clone(), ill_png);
                            }
                        } else {
                            // Optional Vision LLM Art Director pass when an LLM key is configured
                            let ai_plan = try_ai_art_director(
                                host,
                                src,
                                bytes,
                                req.art_direction.as_deref(),
                            )
                            .await;

                            let is_skyline = ai_plan
                                .as_ref()
                                .is_some_and(|p| p.scene_kind == "skyline_3d")
                                || detect_architectural_skyline(&img, req.art_direction.as_deref());

                            if is_skyline {
                                emit(
                                    1,
                                    0.42,
                                    Some("Extruding individual 3D volumetric buildings, sky wash & foliage".to_string()),
                                    None,
                                );
                                let result = synthesize_3d_architectural_skyline(
                                    req,
                                    src,
                                    &img,
                                    ai_plan.as_ref(),
                                    &emit,
                                )?;
                                return Ok(result);
                            }
                        }
                    }
                }
            }

            // Standard CoreML Vision lift + Winged Bone Rig / Multi-Scene Storyboard flywheel
            let chosen_visuals: Vec<(&ProjectSourceItem, &[u8])> = if multi {
                visuals.clone()
            } else {
                visuals.into_iter().take(1).collect()
            };

            emit(
                1,
                0.52,
                Some(if host.vision_capabilities().coreml_available {
                    "Lifting foreground subject via macOS CoreML Vision".to_string()
                } else {
                    "Decomposing foreground & atmosphere layers".to_string()
                }),
                None,
            );

            for (src, bytes) in &chosen_visuals {
                if cutout_by_source.contains_key(&src.id) {
                    continue;
                }
                let effective_bytes: &[u8] = illustrated_by_source
                    .get(&src.id)
                    .map(Vec::as_slice)
                    .unwrap_or(bytes);
                if req.art_direction.is_none() && !illustrated_by_source.contains_key(&src.id) {
                    if let Some(existing) = src.derived.iter().find(|d| d.kind == "cutout") {
                        if let Some(existing_bytes) = req.sources_files.get(&existing.path) {
                            cutout_by_source.insert(src.id.clone(), existing_bytes.clone());
                            continue;
                        }
                    }
                }
                if host.vision_capabilities().ready {
                    if let Ok(res) = host.vision(VisionOp::Decompose, effective_bytes).await {
                        if let Some(cutout) = res.cutout_png {
                            let rel = format!("derived/{}-cutout.png", src.id);
                            let dims = image::load_from_memory(&cutout)
                                .ok()
                                .map(|i| (i.width(), i.height()));
                            let fg_pal = extract_foreground_palette_from_bytes(&cutout, 7);
                            if !fg_pal.is_empty() {
                                if let Some(s) = refined_sources.iter_mut().find(|x| x.id == src.id) {
                                    s.palette = fg_pal.clone();
                                }
                            }
                            let preview_url = format!("data:image/png;base64,{}", B64.encode(&cutout));
                            emit(
                                1,
                                0.56,
                                Some("CoreML foreground lift complete — rigging brushstrokes".to_string()),
                                Some(preview_url),
                            );
                            cutout_by_source.insert(src.id.clone(), cutout.clone());
                            derived_updates.push(DerivedFileUpdate {
                                source_id: src.id.clone(),
                                artifact: DerivedArtifact {
                                    kind: "cutout".to_string(),
                                    path: rel,
                                    media_type: "image/png".to_string(),
                                    width: dims.map(|d| d.0),
                                    height: dims.map(|d| d.1),
                                },
                                bytes: cutout,
                                refined_palette: if fg_pal.is_empty() { None } else { Some(fg_pal) },
                            });
                        }
                        if let Some(mask) = res.mask_png {
                            let rel = format!("derived/{}-mask.png", src.id);
                            let dims = image::load_from_memory(&mask)
                                .ok()
                                .map(|i| (i.width(), i.height()));
                            derived_updates.push(DerivedFileUpdate {
                                source_id: src.id.clone(),
                                artifact: DerivedArtifact {
                                    kind: "mask".to_string(),
                                    path: rel,
                                    media_type: "image/png".to_string(),
                                    width: dims.map(|d| d.0),
                                    height: dims.map(|d| d.1),
                                },
                                bytes: mask,
                                refined_palette: None,
                            });
                        }
                    }
                }
            }

            emit(
                2,
                0.78,
                Some("Sampling painterly strokes, bones & authoring brushwork.pc".to_string()),
                None,
            );

            let hints = ArtDirectionHints::parse(req.art_direction.as_deref());
            let sketch_is_dark =
                is_rough_sketch && matches!(hints.mood_label.as_deref(), Some("nocturne" | "twilight"));
            let sketch_bg_hex: Option<String> = if is_rough_sketch {
                Some(if sketch_is_dark {
                    hints.bg.clone().unwrap_or_else(|| "#0d1324".to_string())
                } else {
                    hints.bg.clone().unwrap_or_else(|| "#f6f1e6".to_string())
                })
            } else {
                hints.bg.clone()
            };

            let (mut pc_files, mut pc_entries) = init_theme_pc(&req.title, &refined_sources);
            let palette = merged_project_palette(&refined_sources);

            let mut paintings = Map::new();
            let mut entities = Map::new();
            let mut scenes = Vec::new();
            let mut pc_component_defs = String::new();
            let mut pc_scene_blocks = String::new();
            let mut any_coreml_cutout = false;
            let mut any_wing_rig = false;

            if is_rough_sketch {
                let (sky_dots, sky_colours) = if sketch_is_dark {
                    (
                        320,
                        vec![
                            "#18243f".to_string(),
                            "#213154".to_string(),
                            "#2b406c".to_string(),
                            "#3a5284".to_string(),
                        ],
                    )
                } else {
                    (
                        240,
                        vec![
                            "#ede4d3".to_string(),
                            "#e5dac6".to_string(),
                            "#f1eadc".to_string(),
                            "#dfd3bc".to_string(),
                        ],
                    )
                };
                entities.insert(
                    "sky".to_string(),
                    json!({
                        "label": if sketch_is_dark { "Night Paper" } else { "Paper Grain" },
                        "dots": sky_dots,
                        "forms": {
                            "main": {
                                "painting": {
                                    "shape": "flock",
                                    "dots": sky_dots,
                                    "colours": sky_colours,
                                },
                                "flows": [{ "kind": "wander", "far": 0.006, "duration": 14 }]
                            }
                        }
                    }),
                );
            } else {
                entities.insert(
                    "sky".to_string(),
                    json!({
                        "label": "Atmosphere",
                        "dots": 1400,
                        "forms": {
                            "main": {
                                "painting": {
                                    "shape": "flock",
                                    "dots": 1400,
                                    "colours": palette.iter().take(4).cloned().collect::<Vec<_>>(),
                                },
                                "flows": [{ "kind": "wander", "far": 0.012, "duration": 10 }]
                            }
                        }
                    }),
                );
            }

            for (idx, (src, bytes)) in chosen_visuals.iter().enumerate() {
                let raw_stem = Path::new(&src.filename)
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("artwork");
                let clean_stem = sanitize_ident(raw_stem, &format!("frame_{}", idx + 1));
                let env_id = if multi {
                    format!("{clean_stem}_env_{}", idx + 1)
                } else {
                    format!("{clean_stem}_env")
                };
                let subj_id = if multi {
                    format!("{clean_stem}_subject_{}", idx + 1)
                } else {
                    format!("{clean_stem}_subject")
                };
                let env_key = format!("src.{raw_stem}.env");
                let subj_key = format!("src.{raw_stem}.subject");

                let effective_bytes: &[u8] = illustrated_by_source
                    .get(&src.id)
                    .map(Vec::as_slice)
                    .unwrap_or(bytes);
                let cutout_slice = cutout_by_source.get(&src.id).map(Vec::as_slice);
                let dot_budget = if is_rough_sketch { 18000 } else { 14000 };
                let decomp = image_to_brushwork_layers_with_cutout(
                    effective_bytes,
                    cutout_slice,
                    raw_stem,
                    dot_budget,
                )?;
                let use_wing_rig =
                    decomp.has_wing_rig && (!is_rough_sketch || sketch_used_ai_image);
                if decomp.used_coreml_cutout {
                    any_coreml_cutout = true;
                }
                if use_wing_rig {
                    any_wing_rig = true;
                }

                let has_env = if let Some(env_painting) = decomp.env_painting {
                    paintings.insert(env_key.clone(), env_painting);
                    entities.insert(
                        env_id.clone(),
                        json!({
                            "label": format!("{raw_stem} (Environment)"),
                            "dots": decomp.env_dots.clamp(800, 2600),
                            "forms": {
                                "main": {
                                    "painting": env_key,
                                    "flows": [
                                        { "kind": "wave", "far": 0.011, "duration": 10.5 }
                                    ]
                                }
                            }
                        }),
                    );
                    true
                } else {
                    false
                };

                if !has_env && decomp.used_coreml_cutout && !is_rough_sketch {
                    entities.insert(
                        "sky".to_string(),
                        json!({
                            "label": "Atmosphere",
                            "dots": 1200,
                            "forms": {
                                "main": {
                                    "painting": {
                                        "shape": "flock",
                                        "dots": 1200,
                                        "colours": ["#0c1322", "#121d33", "#182844", "#213659"]
                                    },
                                    "flows": [{ "kind": "wander", "far": 0.012, "duration": 11 }]
                                }
                            }
                        }),
                    );
                }

                paintings.insert(subj_key.clone(), decomp.subject_painting);

                if use_wing_rig {
                    let hover_swing = json!([
                        {
                            "part": "left_wing",
                            "about": [-0.04, 0.0],
                            "hinge": [0, 1],
                            "angle": 0.68,
                            "duration": 0.95,
                            "power": 0.28,
                            "answers": 0.032,
                            "joints": [
                                { "about": [-0.26, -0.02], "angle": 0.32, "set": 0.08, "late": 0.14, "soft": 0.12 }
                            ]
                        },
                        {
                            "part": "right_wing",
                            "about": [0.04, 0.0],
                            "hinge": [0, 1],
                            "angle": -0.68,
                            "duration": 0.95,
                            "power": 0.28,
                            "joints": [
                                { "about": [0.26, -0.02], "angle": -0.32, "set": -0.08, "late": 0.14, "soft": 0.12 }
                            ]
                        }
                    ]);
                    let soar_swing = json!([
                        {
                            "part": "left_wing",
                            "about": [-0.04, 0.0],
                            "hinge": [0, 1],
                            "angle": 0.36,
                            "set": 0.18,
                            "duration": 1.65,
                            "power": 0.18,
                            "answers": 0.02,
                            "joints": [
                                { "about": [-0.26, -0.02], "angle": 0.18, "set": 0.06, "late": 0.18, "soft": 0.14 }
                            ]
                        },
                        {
                            "part": "right_wing",
                            "about": [0.04, 0.0],
                            "hinge": [0, 1],
                            "angle": -0.36,
                            "set": -0.18,
                            "duration": 1.65,
                            "power": 0.18,
                            "joints": [
                                { "about": [0.26, -0.02], "angle": -0.18, "set": -0.06, "late": 0.18, "soft": 0.14 }
                            ]
                        }
                    ]);
                    entities.insert(
                        subj_id.clone(),
                        json!({
                            "label": format!("{raw_stem} (Winged Subject)"),
                            "dots": decomp.subject_dots.clamp(2400, 14000),
                            "forms": {
                                "hover": {
                                    "painting": subj_key,
                                    "stroke": 0.34,
                                    "swing": hover_swing,
                                    "flows": [{ "kind": "wander", "far": 0.0025, "duration": 6.5 }]
                                },
                                "soar": {
                                    "painting": subj_key,
                                    "stroke": 0.28,
                                    "swing": soar_swing,
                                    "flows": [{ "kind": "wander", "far": 0.004, "duration": 8.0 }]
                                },
                                "perched": {
                                    "painting": subj_key,
                                    "stroke": 0.22,
                                    "still": true
                                }
                            }
                        }),
                    );
                } else {
                    let (subj_dots, subj_stroke, wander_far, wander_dur) = if is_rough_sketch {
                        (decomp.subject_dots.clamp(4000, 18000), 0.18, 0.0020, 7.5)
                    } else {
                        (decomp.subject_dots.clamp(3200, 14000), 0.26, 0.004, 7.0)
                    };
                    let active_motion = sketch_plan_opt
                        .as_ref()
                        .and_then(|p| p.motion.clone())
                        .or_else(|| infer_motion_from_text(req.art_direction.as_deref()));
                    let mut main_form = Map::new();
                    main_form.insert("painting".to_string(), json!(subj_key));
                    main_form.insert("stroke".to_string(), json!(subj_stroke));
                    let mut flows = vec![json!({
                        "kind": "wander",
                        "far": wander_far,
                        "duration": wander_dur
                    })];
                    if let Some(ref m) = active_motion {
                        apply_inferred_motion_to_form(&mut main_form, &mut flows, m, hints.motion_scale);
                    }
                    main_form.insert("flows".to_string(), Value::Array(flows));
                    entities.insert(
                        subj_id.clone(),
                        json!({
                            "label": format!("{raw_stem} (Subject)"),
                            "dots": subj_dots,
                            "forms": {
                                "main": Value::Object(main_form)
                            }
                        }),
                    );
                }

                // If the doodle narrated directional wind or rising sparks/lanterns via arrows or
                // trails, synthesize a live particle stream entity carrying dots in that direction!
                let active_motion = sketch_plan_opt
                    .as_ref()
                    .and_then(|p| p.motion.clone())
                    .or_else(|| infer_motion_from_text(req.art_direction.as_deref()));
                let mut stream_id_opt: Option<String> = None;
                let stream_accent = palette
                    .get(2)
                    .or_else(|| palette.first())
                    .map(String::as_str)
                    .unwrap_or("#e8c47a");
                if let Some(ref m) = active_motion {
                    if let Some((sid, stream_entity, stream_hold)) =
                        build_motion_stream_entity(m, stream_accent, idx)
                    {
                        entities.insert(sid.clone(), stream_entity);
                        stream_id_opt = Some(sid);
                        let _ = stream_hold;
                    }
                }

                let mut holds = Map::new();
                holds.insert("sky".to_string(), json!({ "as": "main", "at": [0, 0], "size": 1.0 }));
                if has_env {
                    holds.insert(env_id.clone(), json!({ "as": "main", "at": [0, 0], "size": 0.94 }));
                }
                if let Some(ref sid) = stream_id_opt {
                    holds.insert(sid.clone(), json!({ "as": "main", "at": [0, 0], "size": 1.0 }));
                }
                if use_wing_rig {
                    holds.insert(
                        subj_id.clone(),
                        json!({
                            "as": "hover",
                            "at": [0, 0],
                            "size": 0.86,
                            "turn": [{ "axis": [1, 0, 0], "angle": -0.24 }]
                        }),
                    );
                    scenes.push(json!({ "name": format!("{raw_stem} — Hover"), "holds": holds }));
                    if !multi {
                        let mut soar_holds = Map::new();
                        soar_holds.insert("sky".to_string(), json!({ "as": "main", "at": [0, 0], "size": 1.0 }));
                        soar_holds.insert(
                            subj_id.clone(),
                            json!({
                                "as": "soar",
                                "at": [0.06, -0.05],
                                "size": 0.78,
                                "turn": [
                                    { "axis": [1, 0, 0], "angle": -0.34 },
                                    { "axis": [0, 1, 0], "angle": 0.22 }
                                ]
                            }),
                        );
                        scenes.push(json!({ "name": format!("{raw_stem} — Soar"), "holds": soar_holds }));

                        let mut perched_holds = Map::new();
                        perched_holds.insert("sky".to_string(), json!({ "as": "main", "at": [0, 0], "size": 1.0 }));
                        perched_holds.insert(subj_id.clone(), json!({ "as": "perched", "at": [0, 0.04], "size": 0.88 }));
                        scenes.push(json!({ "name": format!("{raw_stem} — Perched"), "holds": perched_holds }));
                    }
                } else {
                    holds.insert(subj_id.clone(), json!({ "as": "main", "at": [0, 0], "size": 0.92 }));
                    scenes.push(json!({ "name": raw_stem, "holds": holds }));
                }

                let comp_env = format!("EnvLayer{}", idx + 1);
                let comp_subj = format!("SubjectLayer{}", idx + 1);
                let safe_src = src.filename.replace('"', "'");
                if has_env {
                    pc_component_defs.push_str(&format!(
                        "public component {comp_env} {{\n  render Entity(kind: \"painting\", painting: asset(\"sources/{safe_src}\", layer: \"env\")) {{\n    Flow(kind: \"wave\", duration: 10.5, far: 0.011)\n  }}\n}}\n\n"
                    ));
                }
                if use_wing_rig {
                    pc_component_defs.push_str(&format!(
                        "public component {comp_subj} {{\n  variant hover\n  variant soar\n  variant perched\n\n  render Entity(kind: \"painting\", painting: asset(\"sources/{safe_src}\", layer: \"subject\"), dots: {}) {{\n    style {{\n      stroke: 0.34\n    }}\n    Bone(part: \"left_wing\", about: [-0.04, 0], hinge: [0, 1], angle: 0.68, duration: 0.95, power: 0.28, answers: 0.032) {{\n      Joint(about: [-0.26, -0.02], angle: 0.32, set: 0.08, late: 0.14, soft: 0.12)\n    }}\n    Bone(part: \"right_wing\", about: [0.04, 0], hinge: [0, 1], angle: -0.68, duration: 0.95, power: 0.28) {{\n      Joint(about: [0.26, -0.02], angle: -0.32, set: -0.08, late: 0.14, soft: 0.12)\n    }}\n    Flow(kind: \"wander\", duration: 6.5, far: 0.0025)\n  }}\n}}\n\n",
                        decomp.subject_dots.clamp(2400, 14000)
                    ));
                } else {
                    pc_component_defs.push_str(&format!(
                        "public component {comp_subj} {{\n  render Entity(kind: \"painting\", painting: asset(\"sources/{safe_src}\", layer: \"subject\")) {{\n    Flow(kind: \"wander\", duration: 7, far: 0.004)\n  }}\n}}\n\n"
                    ));
                }

                let env_line = if has_env {
                    format!("      {comp_env} {env_id}(at: [0, 0], size: 0.94)\n")
                } else {
                    String::new()
                };
                if use_wing_rig {
                    pc_scene_blocks.push_str(&format!(
                        "    Scene scene_{}(name: \"{} — Hover\") {{\n      Atmosphere sky(at: [0, 0], size: 1)\n{env_line}      {comp_subj} {subj_id}(hover: true, at: [0, 0], size: 0.86)\n    }}\n",
                        idx + 1,
                        raw_stem.replace('"', "'"),
                    ));
                    if !multi {
                        pc_scene_blocks.push_str(&format!(
                            "    Scene scene_{}_soar extends scene_{}(name: \"{} — Soar\") {{\n      {comp_subj} {subj_id}(soar: true, at: [0.06, -0.05], size: 0.78)\n    }}\n",
                            idx + 1,
                            idx + 1,
                            raw_stem.replace('"', "'"),
                        ));
                        pc_scene_blocks.push_str(&format!(
                            "    Scene scene_{}_perched extends scene_{}(name: \"{} — Perched\") {{\n      {comp_subj} {subj_id}(perched: true, at: [0, 0.04], size: 0.88)\n    }}\n",
                            idx + 1,
                            idx + 1,
                            raw_stem.replace('"', "'"),
                        ));
                    }
                } else {
                    pc_scene_blocks.push_str(&format!(
                        "    Scene scene_{}(name: \"{}\") {{\n      Atmosphere sky(at: [0, 0], size: 1)\n{env_line}      {comp_subj} {subj_id}(at: [0, 0], size: 0.92)\n    }}\n",
                        idx + 1,
                        raw_stem.replace('"', "'"),
                    ));
                }
            }

            let mut book_obj = Map::new();
            book_obj.insert("title".to_string(), json!(req.title));
            if is_rough_sketch {
                let bg = sketch_bg_hex
                    .as_deref()
                    .unwrap_or(if sketch_is_dark { "#0d1324" } else { "#f6f1e6" });
                book_obj.insert(
                    "look".to_string(),
                    json!({
                        "bg": bg,
                        "paper": if sketch_is_dark { 0.16 } else { 0.24 },
                        "relief": if sketch_is_dark { 0.08 } else { 0.14 },
                        "wideBy": 1.18,
                        "dab": 0.34,
                        "big": 1.15
                    }),
                );
            } else if let Some(ref bg) = sketch_bg_hex {
                book_obj.insert("look".to_string(), json!({ "bg": bg }));
            }
            book_obj.insert(
                "changes".to_string(),
                json!({
                    "wind": {
                        "duration": (3.4 / hints.motion_scale).clamp(1.8, 7.0),
                        "river": "chance",
                        "keeps": 1,
                        "shows": 0.14,
                        "drift": (0.3 * hints.motion_scale).clamp(0.1, 0.7),
                        "paces": { "least": 0.35, "most": 0.75, "far": 2.0, "uneven": 0.3, "gusts": 0.4 }
                    }
                }),
            );
            book_obj.insert("entities".to_string(), Value::Object(entities));
            book_obj.insert("scenes".to_string(), Value::Array(scenes.clone()));
            book_obj.insert("paintings".to_string(), Value::Object(paintings));
            let book = Value::Object(book_obj);

            let brushwork_pc = format!(
                "target dotwork/brushwork\n\nimport \"./theme.pc\" as theme\n\npublic component Atmosphere {{\n  render Entity(kind: \"flock\") {{\n    style {{\n      color: var(theme.deep)\n      ink: var(theme.ink)\n    }}\n  }}\n}}\n\n{pc_component_defs}public component ProjectBook {{\n  render Book(name: \"{}\") {{\n{pc_scene_blocks}  }}\n}}\n",
                req.title.replace('"', "'")
            );

            pc_files.insert("brushwork.pc".to_string(), brushwork_pc);
            pc_entries.push(PcEntrypoint {
                id: "brushwork".to_string(),
                path: "brushwork.pc".to_string(),
                target: "dotwork/brushwork".to_string(),
                label: style_label.to_string(),
                active: true,
            });

            let book_bytes = serde_json::to_vec(&book).map_err(|e| e.to_string())?;
            let thumb_bg_rgba: Option<[u8; 4]> = sketch_bg_hex
                .as_deref()
                .and_then(parse_hex)
                .map(|[r, g, b]| [r, g, b, 255]);
            let preview_png = chosen_visuals
                .first()
                .and_then(|(src, b)| {
                    let eff: &[u8] = illustrated_by_source
                        .get(&src.id)
                        .map(Vec::as_slice)
                        .unwrap_or(b);
                    image::load_from_memory(eff).ok()
                })
                .and_then(|img| match thumb_bg_rgba {
                    Some(bg) => encode_framed_thumbnail_on_bg(&img, 560, 350, bg).ok(),
                    None => encode_framed_thumbnail(&img, 560, 350).ok(),
                });

            let mood_suffix = hints
                .mood_label
                .as_deref()
                .map(|m| format!(" with a {m} feel"))
                .unwrap_or_default();
            let has_user_direction = req
                .art_direction
                .as_deref()
                .map(str::trim)
                .is_some_and(|s| !s.is_empty());
            let motion_note_opt = sketch_plan_opt
                .as_ref()
                .and_then(|p| p.motion.as_ref())
                .and_then(|m| m.note.clone())
                .or_else(|| {
                    infer_motion_from_text(req.art_direction.as_deref()).and_then(|m| m.note)
                });
            let staged_variations = if is_rough_sketch && has_user_direction {
                build_sketch_variation_proposals(
                    req.art_direction.as_deref(),
                    sketch_is_dark,
                    sketch_plan_opt.as_ref(),
                )
            } else {
                Vec::new()
            };

            let (summary, quick_replies) = if is_rough_sketch {
                let default_replies = default_sketch_quick_replies(
                    sketch_plan_opt
                        .as_ref()
                        .map(|p| p.interpretation.as_str())
                        .unwrap_or("dress_up"),
                );
                let replies = sketch_plan_opt
                    .as_ref()
                    .filter(|p| !p.quick_replies.is_empty())
                    .map(|p| p.quick_replies.clone())
                    .unwrap_or(default_replies);

                let motion_line = motion_note_opt
                    .as_deref()
                    .map(|n| format!(" {n}"))
                    .unwrap_or_default();

                if sketch_minimal_ink_requested {
                    (
                        format!(
                            "Kept your original ink lines minimal and crisp on warm textured paper.{motion_line} Toggle between the 3 looks below to see which feel fits best."
                        ),
                        replies,
                    )
                } else if sketch_used_ai_image {
                    let feeling = sketch_feeling_note
                        .as_deref()
                        .unwrap_or("warm whimsical storybook gouache");
                    let lead = sketch_plan_opt
                        .as_ref()
                        .and_then(|p| p.chat_note.clone())
                        .unwrap_or_else(|| {
                            format!(
                                "Turned your rough sketch into a full-color {feeling} illustration on textured paper."
                            )
                        });
                    let lead_with_motion = if motion_line.is_empty()
                        || lead.to_ascii_lowercase().contains("wind")
                        || lead.to_ascii_lowercase().contains("walk")
                        || lead.to_ascii_lowercase().contains("orbit")
                        || lead.to_ascii_lowercase().contains("breeze")
                    {
                        lead
                    } else {
                        format!("{lead}{motion_line}")
                    };
                    if !staged_variations.is_empty() {
                        (
                            format!(
                                "{lead_with_motion}\n\nI put 3 takes below you can click between right here on the canvas — tap any to preview, then keep the one you love."
                            ),
                            Vec::new(),
                        )
                    } else {
                        let question = sketch_plan_opt
                            .as_ref()
                            .and_then(|p| p.follow_up_question.clone())
                            .or_else(|| {
                                if !has_user_direction {
                                    Some("What feel or motion are you imagining? Pick a direction below or tell me in your own words.".to_string())
                                } else {
                                    None
                                }
                            });
                        let text = match question {
                            Some(q) => format!("{lead_with_motion}\n\n{q}"),
                            None => lead_with_motion,
                        };
                        (text, replies)
                    }
                } else if sketch_is_dark {
                    let tail = if !staged_variations.is_empty() {
                        "Click between the 3 takes below to compare looks live."
                    } else {
                        "What feel or motion are you imagining?"
                    };
                    (
                        format!(
                            "Lifted your rough sketch as luminous chalk strokes on indigo paper.{motion_line} {tail}"
                        ),
                        if staged_variations.is_empty() { replies } else { Vec::new() },
                    )
                } else {
                    let tail = if !staged_variations.is_empty() {
                        "I put 3 takes below you can click between live on the canvas — tap any to compare and keep your favorite."
                    } else {
                        "What feel or motion are you imagining? Pick a direction below or describe how you want it to move."
                    };
                    (
                        format!(
                            "Lifted your rough sketch onto warm textured paper with crisp ink strokes and soft washes.{motion_line}\n\n{tail}"
                        ),
                        if staged_variations.is_empty() { replies } else { Vec::new() },
                    )
                }
            } else {
                let s = match (any_coreml_cutout, any_wing_rig) {
                    (true, true) => format!(
                        "Lifted your subject off the background, added gentle wing motion, and set up {} live views (Hover, Soar, and Perched){mood_suffix}.",
                        scenes.len()
                    ),
                    (true, false) => format!(
                        "Lifted your subject off the background and painted it onto the canvas with soft motion{mood_suffix}."
                    ),
                    _ => format!(
                        "Painted your image onto the canvas with gentle atmospheric motion{mood_suffix}."
                    ),
                };
                (s, Vec::new())
            };

            emit(3, 1.0, Some("Brushwork stage ready".to_string()), None);

            Ok(EngineSynthesisResult {
                output: SynthesizedOutput {
                    style_id: req.style_id.clone(),
                    engine: "particle".to_string(),
                    render_module_id: None,
                    pc_files,
                    pc_entries,
                    book_json: Some(book_bytes),
                    preview_png,
                    summary,
                    quick_replies,
                    staged_variations,
                },
                derived_updates,
            })
        })
    }
}

// =============================================================================
// Vision LLM Art Direction Plan (optional when GEMINI_API_KEY / ANTHROPIC_API_KEY is set)
// =============================================================================

#[derive(Debug, Clone)]
struct AiBuildingBox {
    id: String,
    label: String,
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
    depth: f32,
    extrusion: f32,
}

#[derive(Debug, Clone)]
struct AiArtPlan {
    scene_kind: String,
    buildings: Vec<AiBuildingBox>,
}

async fn try_ai_art_director(
    host: &dyn SynthesisHost,
    src: &ProjectSourceItem,
    bytes: &[u8],
    art_direction: Option<&str>,
) -> Option<AiArtPlan> {
    if !host.ai_capabilities().ready {
        return None;
    }
    let mime = if src.media_type.starts_with("image/") {
        src.media_type.clone()
    } else {
        "image/png".to_string()
    };
    let dir_note = art_direction
        .filter(|s| !s.trim().is_empty())
        .map(|d| format!("\nArtist's direction: {d}"))
        .unwrap_or_default();
    let system = "You are a spatial 3D Art Director for Brushwork (a 3D painterly particle engine). \
                  Analyze the illustration and return strict JSON ONLY.";
    let prompt = format!(
        "Classify this illustration and, if it depicts buildings/architecture/cityscape, identify every major distinct building (up to 16) with normalized bounding boxes [x0, y0, x1, y1] in 0..1, staggered depth (-0.18 foreground to +0.34 distant towers), and 3D extrusion ratio (0.45..0.95).{dir_note}\n\
         Return JSON:\n\
         {{\"sceneKind\": \"skyline_3d\" | \"winged_subject\" | \"multiplane_scene\", \
           \"buildings\": [{{\"id\": \"ids_center\", \"label\": \"IDS Center\", \"bbox\": [0.31, 0.14, 0.41, 0.80], \"depth\": 0.24, \"extrusion\": 0.72}}]}}"
    );
    let val = host
        .ai_vision_json(
            system,
            &prompt,
            &[VisionImageInput {
                mime_type: mime,
                data_base64: B64.encode(bytes),
            }],
        )
        .await
        .ok()?;
    let scene_kind = val
        .get("sceneKind")
        .and_then(Value::as_str)
        .unwrap_or("multiplane_scene")
        .to_string();
    let mut buildings = Vec::new();
    if let Some(arr) = val.get("buildings").and_then(Value::as_array) {
        for (i, item) in arr.iter().take(18).enumerate() {
            let Some(bb) = item.get("bbox").and_then(Value::as_array) else {
                continue;
            };
            if bb.len() != 4 {
                continue;
            }
            let x0 = bb[0].as_f64().unwrap_or(0.0).clamp(0.0, 1.0) as f32;
            let y0 = bb[1].as_f64().unwrap_or(0.0).clamp(0.0, 1.0) as f32;
            let x1 = bb[2].as_f64().unwrap_or(0.0).clamp(0.0, 1.0) as f32;
            let y1 = bb[3].as_f64().unwrap_or(0.0).clamp(0.0, 1.0) as f32;
            if x1 - x0 < 0.02 || y1 - y0 < 0.08 {
                continue;
            }
            let raw_id = item
                .get("id")
                .and_then(Value::as_str)
                .unwrap_or("tower");
            let id = sanitize_ident(raw_id, &format!("tower_{}", i + 1));
            let label = item
                .get("label")
                .and_then(Value::as_str)
                .unwrap_or(&id)
                .to_string();
            let depth = item
                .get("depth")
                .and_then(Value::as_f64)
                .unwrap_or(0.1)
                .clamp(-0.22, 0.42) as f32;
            let extrusion = item
                .get("extrusion")
                .and_then(Value::as_f64)
                .unwrap_or(0.68)
                .clamp(0.35, 1.1) as f32;
            buildings.push(AiBuildingBox {
                id,
                label,
                x0,
                y0,
                x1,
                y1,
                depth,
                extrusion,
            });
        }
    }
    Some(AiArtPlan {
        scene_kind,
        buildings,
    })
}

// =============================================================================
// Local CV Architectural Skyline Detector & 3D Volumetric Extrusion Builder
// =============================================================================

fn is_paper_or_transparent(px: [u8; 4]) -> bool {
    px[3] < 24 || (px[0] > 246 && px[1] > 246 && px[2] > 246)
}

fn pixel_lum(px: [u8; 4]) -> f32 {
    0.299 * px[0] as f32 + 0.587 * px[1] as f32 + 0.114 * px[2] as f32
}

fn pixel_chroma(px: [u8; 4]) -> f32 {
    let hi = px[0].max(px[1]).max(px[2]) as f32;
    let lo = px[0].min(px[1]).min(px[2]) as f32;
    (hi - lo) / 255.0
}

/// Detect whether an illustration depicts an architectural skyline / cityscape (either by wide
/// panoramic multi-column vertical geometry + stepped roofline, or by explicit user direction).
fn detect_architectural_skyline(img: &DynamicImage, art_direction: Option<&str>) -> bool {
    if let Some(dir) = art_direction {
        let lower = dir.to_ascii_lowercase();
        if lower.contains("building")
            || lower.contains("skyline")
            || lower.contains("city")
            || lower.contains("tower")
            || lower.contains("3d")
        {
            return true;
        }
    }
    let (w, h) = img.dimensions();
    if w == 0 || h == 0 {
        return false;
    }
    let aspect = w as f32 / h as f32;
    let probe = img.resize_exact(240, (240.0 / aspect).round().clamp(64.0, 200.0) as u32, FilterType::Triangle).to_rgba8();
    let (pw, ph) = probe.dimensions();

    // Measure strong vertical architectural edge energy vs horizontal edge energy in the middle band
    let mut vert_edges = 0.0f32;
    let mut horiz_edges = 0.0f32;
    let mut opaque_px = 0u32;
    for y in (ph / 6)..(ph * 5 / 6) {
        for x in 1..(pw - 1) {
            let p = probe.get_pixel(x, y).0;
            if is_paper_or_transparent(p) {
                continue;
            }
            opaque_px += 1;
            let l_left = pixel_lum(probe.get_pixel(x - 1, y).0);
            let l_right = pixel_lum(probe.get_pixel(x + 1, y).0);
            let l_up = pixel_lum(probe.get_pixel(x, y.saturating_sub(1)).0);
            let l_down = pixel_lum(probe.get_pixel(x, (y + 1).min(ph - 1)).0);
            let dx = (l_right - l_left).abs();
            let dy = (l_down - l_up).abs();
            if dx > 22.0 && dx > dy * 1.35 {
                vert_edges += 1.0;
            }
            if dy > 22.0 && dy > dx * 1.35 {
                horiz_edges += 1.0;
            }
        }
    }
    let vert_density = vert_edges / opaque_px.max(1) as f32;
    aspect >= 1.55 && vert_density >= 0.032 && vert_edges >= horiz_edges * 0.65
}

#[derive(Debug, Clone)]
struct DetectedBuilding {
    id: String,
    label: String,
    x0: u32,
    x1: u32,
    y_top: u32,
    y_bot: u32,
    depth: f32,
    extrusion_ratio: f32,
}

/// Analyze a panoramic architectural watercolor/illustration into:
/// - individual 3D volumetric building segments (each with its own painted front facade,
///   shaded 3D left/right side walls, 3D roof cap, and staggered parallax depth),
/// - a soft pastel atmospheric `sky_wash` layer behind the skyline,
/// - a swaying `foliage_base` foreground layer along the bottom edge!
fn synthesize_3d_architectural_skyline<F>(
    req: &SynthesisRequest,
    src: &ProjectSourceItem,
    orig_img: &DynamicImage,
    ai_plan: Option<&AiArtPlan>,
    emit: &F,
) -> Result<EngineSynthesisResult, String>
where
    F: Fn(usize, f32, Option<String>, Option<String>),
{
    let rgba_full = orig_img.to_rgba8();
    let (ow, oh) = rgba_full.dimensions();

    // Tight crop around non-empty artwork
    let mut min_x = ow;
    let mut min_y = oh;
    let mut max_x = 0u32;
    let mut max_y = 0u32;
    for y in 0..oh {
        for x in 0..ow {
            if !is_paper_or_transparent(rgba_full.get_pixel(x, y).0) {
                min_x = min_x.min(x);
                min_y = min_y.min(y);
                max_x = max_x.max(x);
                max_y = max_y.max(y);
            }
        }
    }
    if max_x <= min_x || max_y <= min_y {
        return Err("Skyline image contains no visible painted pixels".to_string());
    }
    let crop_w = max_x - min_x + 1;
    let crop_h = max_y - min_y + 1;
    let cropped = orig_img.crop_imm(min_x, min_y, crop_w, crop_h);
    let aspect = (crop_h as f32 / crop_w.max(1) as f32).clamp(0.28, 1.2);

    // High-resolution analysis grid
    let gw = 360u32;
    let gh = ((gw as f32) * aspect).round().max(110.0) as u32;
    let grid = cropped
        .resize_exact(gw, gh, FilterType::Triangle)
        .to_rgba8();

    // 1. Classify every pixel: soft pastel sky wash vs structured architectural body vs bottom foliage
    let mut roof_y = vec![gh; gw as usize];
    let mut base_y = vec![(gh * 84) / 100; gw as usize];
    let mut v_edge_col = vec![0.0f32; gw as usize];

    for x in 0..gw {
        let mut found_roof = false;
        let mut bottom_opaque = 0u32;
        for y in 0..gh {
            let p = grid.get_pixel(x, y).0;
            if is_paper_or_transparent(p) {
                continue;
            }
            bottom_opaque = y;
            let lum = pixel_lum(p);
            let chroma = pixel_chroma(p);
            let l_left = pixel_lum(grid.get_pixel(x.saturating_sub(1), y).0);
            let l_right = pixel_lum(grid.get_pixel((x + 1).min(gw - 1), y).0);
            let l_up = pixel_lum(grid.get_pixel(x, y.saturating_sub(1)).0);
            let l_down = pixel_lum(grid.get_pixel(x, (y + 1).min(gh - 1)).0);
            let grad = (l_right - l_left).abs() + (l_down - l_up).abs();

            // Crisp building rooflines in watercolor illustrations have dark ink edges (`lum < 152`)
            // OR saturated/solid architectural mass (`lum < 178 && chroma > 0.14`) sustained downward;
            // pastel sky washes are high-luminance (`lum > 180`) soft low-gradient watercolor clouds.
            let is_ink_or_solid = lum < 152.0 || (lum < 178.0 && chroma > 0.14) || (grad > 46.0 && lum < 192.0);
            if !found_roof && is_ink_or_solid && y >= (gh * 5) / 100 {
                // Verify sustained building structure below (avoid triggering on faint sky brush flecks)
                let mut solid_below = 0u32;
                for dy in 1..=6 {
                    let pb = grid.get_pixel(x, (y + dy).min(gh - 1)).0;
                    if !is_paper_or_transparent(pb) && pixel_lum(pb) < 204.0 {
                        solid_below += 1;
                    }
                }
                if solid_below >= 4 {
                    roof_y[x as usize] = y;
                    found_roof = true;
                }
            }
            if found_roof && y < (gh * 84) / 100 {
                let dx = (l_right - l_left).abs();
                let dy = (l_down - l_up).abs();
                if dx > 16.0 && dx >= dy * 1.1 {
                    v_edge_col[x as usize] += dx / 255.0;
                }
            }
        }
        if bottom_opaque > (gh * 60) / 100 {
            base_y[x as usize] = ((bottom_opaque as f32) * 0.90).round() as u32;
        }
    }

    // Light 3-tap median smoothing on roofline to avoid 1px noise while preserving crisp spires
    let raw_roof = roof_y.clone();
    for x in 1..(gw as usize - 1) {
        let mut tri = [raw_roof[x - 1], raw_roof[x], raw_roof[x + 1]];
        tri.sort_unstable();
        roof_y[x] = tri[1];
    }

    // 2. Build building segments: prefer Vision LLM bounding boxes if provided, otherwise segment locally!
    let mut buildings: Vec<DetectedBuilding> = Vec::new();
    if let Some(plan) = ai_plan.filter(|p| p.buildings.len() >= 4) {
        for b in &plan.buildings {
            let x0 = ((b.x0 * gw as f32).round() as u32).min(gw - 2);
            let x1 = ((b.x1 * gw as f32).round() as u32).clamp(x0 + 4, gw - 1);
            let y0 = ((b.y0 * gh as f32).round() as u32).min(gh - 4);
            let y1 = ((b.y1 * gh as f32).round() as u32).clamp(y0 + 10, gh - 1);
            buildings.push(DetectedBuilding {
                id: b.id.clone(),
                label: b.label.clone(),
                x0,
                x1,
                y_top: y0,
                y_bot: y1,
                depth: b.depth,
                extrusion_ratio: b.extrusion,
            });
        }
    } else {
        buildings = segment_skyline_buildings_local(&grid, &roof_y, &base_y, &v_edge_col);
    }

    let hints = ArtDirectionHints::parse(req.art_direction.as_deref());
    for b in &mut buildings {
        b.extrusion_ratio = (b.extrusion_ratio * hints.extrusion_scale).clamp(0.35, 1.15);
    }

    emit(
        1,
        0.58,
        Some(format!(
            "Particleizing {} 3D volumetric buildings + sky wash + foreground foliage",
            buildings.len()
        )),
        None,
    );

    // 3. Build Brushwork paintings + entities
    let mut paintings = Map::new();
    let mut entities = Map::new();
    let mut children_elev = Map::new();
    let mut children_orbit_l = Map::new();
    let mut children_orbit_r = Map::new();
    let mut pc_component_defs = String::new();
    let mut pc_child_lines = String::new();

    // 3a. Soft pastel watercolor Sky Wash layer (pushed far back at depth +0.42 so buildings float in front)
    let sky_painting = build_sky_wash_painting(&grid, &roof_y, 2400);
    paintings.insert("skyline.sky_wash".to_string(), sky_painting);
    entities.insert(
        "sky_wash".to_string(),
        json!({
            "label": "Watercolor Sky Wash",
            "dots": 2400,
            "forms": {
                "main": {
                    "painting": "skyline.sky_wash",
                    "stroke": 0.18,
                    "flows": [
                        { "kind": "wander", "far": 0.014, "duration": 18.0 }
                    ]
                }
            }
        }),
    );
    pc_component_defs.push_str(
        "public component SkyWash {\n  prop depth = 0.38\n  render Entity(kind: \"painting\", painting: asset(\"derived/sky_wash.json\"), dots: 2600) {\n    style {\n      stroke: 0.18\n    }\n    Flow(kind: \"wander\", duration: 18, far: 0.014)\n  }\n}\n\n",
    );

    // 3b. Every individual 3D volumetric building entity (`x, y, z, c, a`)!
    let safe_src = src.filename.replace('"', "'");
    let total_bldg_budget: usize = 18500;
    let total_area: f32 = buildings
        .iter()
        .map(|b| ((b.x1 - b.x0).max(4) * (b.y_bot - b.y_top).max(10)) as f32)
        .sum::<f32>()
        .max(1.0);

    for (idx, b) in buildings.iter().enumerate() {
        let area = ((b.x1 - b.x0).max(4) * (b.y_bot - b.y_top).max(10)) as f32;
        let dot_budget = ((area / total_area) * total_bldg_budget as f32)
            .round()
            .clamp(680.0, 2100.0) as usize;
        let painting_key = format!("skyline.{}", b.id);
        let (painting_val, actual_dots) = build_3d_extruded_building_painting(
            &grid,
            &roof_y,
            b,
            dot_budget,
            0x9e37_79b9u32.wrapping_add((idx as u32).wrapping_mul(2_654_435_761)),
        );
        paintings.insert(painting_key.clone(), painting_val);

        entities.insert(
            b.id.clone(),
            json!({
                "label": b.label,
                "dots": actual_dots,
                "forms": {
                    "main": {
                        "painting": painting_key,
                        "stroke": 0.24,
                        "flows": [
                            { "kind": "wander", "far": 0.0014, "duration": 9.5 + (idx % 4) as f32 * 1.4 }
                        ]
                    }
                }
            }),
        );

        // Exact normalized placement inside the unified `city_diorama` parent coordinate frame
        let nx0 = b.x0 as f32 / gw as f32;
        let nx1 = b.x1 as f32 / gw as f32;
        let ny0 = b.y_top as f32 / gh as f32;
        let ny1 = b.y_bot as f32 / gh as f32;
        let cx = ((nx0 + nx1) * 0.5 - 0.5) as f64;
        let cy = (((ny0 + ny1) * 0.5 - 0.5) * aspect) as f64;
        let size = (nx1 - nx0).max(0.03) as f64;

        let child_hold = json!({
            "as": "main",
            "at": [round4(cx), round4(cy)],
            "size": round4(size),
            "depth": round4(b.depth as f64)
        });
        children_elev.insert(b.id.clone(), child_hold.clone());
        children_orbit_l.insert(b.id.clone(), child_hold.clone());
        children_orbit_r.insert(b.id.clone(), child_hold);

        let comp_name = to_pascal_ident(&b.id, &format!("Tower{}", idx + 1));
        pc_component_defs.push_str(&format!(
            "public component {comp_name} {{\n  prop depth = {}\n  render Entity(kind: \"painting\", painting: asset(\"sources/{safe_src}\", layer: \"{}\"), dots: {actual_dots}) {{\n    style {{\n      stroke: 0.24\n    }}\n    Flow(kind: \"wander\", duration: {}, far: 0.0014)\n  }}\n}}\n\n",
            round4(b.depth as f64),
            b.id,
            9.5 + (idx % 4) as f32 * 1.4
        ));
        pc_child_lines.push_str(&format!(
            "      {comp_name} {}(at: [{}, {}], size: {}, depth: {})\n",
            b.id,
            round4(cx),
            round4(cy),
            round4(size),
            round4(b.depth as f64),
        ));
    }

    // 3c. Swaying foreground watercolor foliage & tree canopy at the base (`depth: -0.32`)
    let (foliage_painting, foliage_dots) = build_foliage_base_painting(&grid, &base_y, 2600);
    if foliage_dots >= 120 {
        paintings.insert("skyline.foliage_base".to_string(), foliage_painting);
        entities.insert(
            "foliage_base".to_string(),
            json!({
                "label": "Watercolor Foliage",
                "dots": foliage_dots,
                "forms": {
                    "main": {
                        "painting": "skyline.foliage_base",
                        "stroke": 0.30,
                        "flows": [
                            { "kind": "wave", "far": 0.006, "duration": 6.2 }
                        ]
                    }
                }
            }),
        );
        let fol_hold = json!({
            "as": "main",
            "at": [0.0, round4((0.36 * aspect) as f64)],
            "size": 1.0,
            "depth": -0.32
        });
        children_elev.insert("foliage_base".to_string(), fol_hold.clone());
        children_orbit_l.insert("foliage_base".to_string(), fol_hold.clone());
        children_orbit_r.insert("foliage_base".to_string(), fol_hold);

        pc_component_defs.push_str(&format!(
            "public component FoliageBase {{\n  prop depth = -0.32\n  render Entity(kind: \"painting\", painting: asset(\"sources/{safe_src}\", layer: \"foliage\"), dots: {foliage_dots}) {{\n    style {{\n      stroke: 0.30\n    }}\n    Flow(kind: \"wave\", duration: 6.2, far: 0.006)\n  }}\n}}\n\n"
        ));
        pc_child_lines.push_str(&format!(
            "      FoliageBase foliage_base(at: [0, {}], size: 1, depth: -0.32)\n",
            round4((0.36 * aspect) as f64)
        ));
    }

    // 3d. Unified 3D City Diorama Parent (holds `sky_wash` behind + all 3D buildings + foliage as children!)
    // Giving `city_diorama` a gentle 3D yaw swing immediately reveals every building's 3D extruded
    // side walls, rooftops, and depth parallax live on the canvas!
    entities.insert(
        "city_diorama".to_string(),
        json!({
            "label": "3D City Diorama",
            "dots": 2400,
            "forms": {
                "living": {
                    "painting": "skyline.sky_wash",
                    "stroke": 0.16,
                    "flows": [{ "kind": "wander", "far": 0.012, "duration": 18.0 }]
                }
            }
        }),
    );

    let mut holds_scene_1 = Map::new();
    holds_scene_1.insert(
        "city_diorama".to_string(),
        json!({
            "as": "living",
            "at": [0.0, 0.02],
            "size": 0.94,
            "depth": 0.34,
            "turn": [
                { "axis": [1, 0, 0], "angle": -0.09 },
                { "axis": [0, 1, 0], "angle": 0.16 }
            ],
            "swing": {
                "about": [0, 0],
                "axis": [0, 1, 0],
                "angle": (0.24 * hints.motion_scale.sqrt()).clamp(0.12, 0.42),
                "duration": (10.5 / hints.motion_scale).clamp(5.0, 22.0)
            },
            "children": children_elev
        }),
    );

    let mut holds_scene_2 = Map::new();
    holds_scene_2.insert(
        "city_diorama".to_string(),
        json!({
            "as": "living",
            "at": [0.0, 0.03],
            "size": 0.92,
            "depth": 0.34,
            "turn": [
                { "axis": [1, 0, 0], "angle": -0.15 },
                { "axis": [0, 1, 0], "angle": -0.44 }
            ],
            "children": children_orbit_l
        }),
    );

    let mut holds_scene_3 = Map::new();
    holds_scene_3.insert(
        "city_diorama".to_string(),
        json!({
            "as": "living",
            "at": [0.0, 0.03],
            "size": 0.92,
            "depth": 0.34,
            "turn": [
                { "axis": [1, 0, 0], "angle": -0.15 },
                { "axis": [0, 1, 0], "angle": 0.44 }
            ],
            "children": children_orbit_r
        }),
    );

    let scenes = vec![
        json!({ "name": "Skyline — Living 3D", "holds": holds_scene_1 }),
        json!({ "name": "Skyline — 3/4 Orbit Left", "holds": holds_scene_2 }),
        json!({ "name": "Skyline — 3/4 Orbit Right", "holds": holds_scene_3 }),
    ];

    emit(
        2,
        0.84,
        Some("Writing editable Paperclip theme.pc & brushwork.pc".to_string()),
        None,
    );

    let (mut pc_files, mut pc_entries) = init_theme_pc(&req.title, &req.sources);
    let brushwork_pc = format!(
        "target dotwork/brushwork\n\nimport \"./theme.pc\" as theme\n\n{pc_component_defs}public component ProjectBook {{\n  render Book(name: \"{}\") {{\n    Scene living_3d(name: \"Skyline — Living 3D\") {{\n      SkyWash sky_wash(at: [0, 0], size: 1, depth: 0.42)\n{pc_child_lines}    }}\n    Scene orbit_left extends living_3d(name: \"Skyline — 3/4 Orbit Left\") {{\n      SkyWash sky_wash(at: [0, 0], size: 1, depth: 0.42)\n    }}\n    Scene orbit_right extends living_3d(name: \"Skyline — 3/4 Orbit Right\") {{\n      SkyWash sky_wash(at: [0, 0], size: 1, depth: 0.42)\n    }}\n  }}\n}}\n",
        req.title.replace('"', "'")
    );
    pc_files.insert("brushwork.pc".to_string(), brushwork_pc);
    pc_entries.push(PcEntrypoint {
        id: "brushwork".to_string(),
        path: "brushwork.pc".to_string(),
        target: "dotwork/brushwork".to_string(),
        label: "3D Living Skyline".to_string(),
        active: true,
    });

    let mut book_obj = Map::new();
    book_obj.insert("title".to_string(), json!(req.title));
    if let Some(ref bg) = hints.bg {
        book_obj.insert("look".to_string(), json!({ "bg": bg }));
    }
    book_obj.insert(
        "changes".to_string(),
        json!({
            "wind": {
                "duration": (3.2 / hints.motion_scale).clamp(1.6, 7.0),
                "river": "chance",
                "keeps": 1,
                "shows": 0.14,
                "drift": (0.28 * hints.motion_scale).clamp(0.08, 0.65),
                "paces": { "least": 0.35, "most": 0.75, "far": 1.8, "uneven": 0.25, "gusts": 0.35 }
            }
        }),
    );
    book_obj.insert("entities".to_string(), Value::Object(entities));
    book_obj.insert("scenes".to_string(), Value::Array(scenes));
    book_obj.insert("paintings".to_string(), Value::Object(paintings));
    let book = Value::Object(book_obj);

    let book_bytes = serde_json::to_vec(&book).map_err(|e| e.to_string())?;
    let preview_png = encode_framed_thumbnail(orig_img, 560, 350).ok();

    emit(
        3,
        1.0,
        Some(format!("{} 3D buildings ready on Brushwork stage", buildings.len())),
        None,
    );

    Ok(EngineSynthesisResult {
        output: SynthesizedOutput {
            style_id: req.style_id.clone(),
            engine: "particle".to_string(),
            render_module_id: None,
            pc_files,
            pc_entries,
            book_json: Some(book_bytes),
            preview_png,
            summary: format!(
                "Built a 3D painterly skyline with {} layered buildings, a drifting watercolor sky, and softly swaying foreground foliage.",
                buildings.len()
            ),
            quick_replies: vec![],
            staged_variations: vec![],
        },
        derived_updates: vec![],
    })
}

/// Segment an architectural skyline into 10–16 distinct vertical building towers using roofline
/// steps, vertical ink outlines, and width splitting.
fn segment_skyline_buildings_local(
    grid: &RgbaImage,
    roof_y: &[u32],
    base_y: &[u32],
    v_edge_col: &[f32],
) -> Vec<DetectedBuilding> {
    let (gw, gh) = grid.dimensions();
    let gw_usize = gw as usize;

    // Score boundary strength at every column x (roofline height jumps + vertical ink edge spikes)
    let mut boundary_score = vec![0.0f32; gw_usize];
    for x in 3..(gw_usize - 3) {
        let left_r = (roof_y[x - 2] + roof_y[x - 1]) as f32 * 0.5;
        let right_r = (roof_y[x + 1] + roof_y[x + 2]) as f32 * 0.5;
        let roof_jump = (right_r - left_r).abs() / (gh as f32 * 0.14);
        let edge_peak = v_edge_col[x] / 6.5;
        boundary_score[x] = roof_jump * 1.45 + edge_peak * 0.75;
    }

    // Find active horizontal span where buildings actually exist
    let mut x_start = 0usize;
    let mut x_end = gw_usize - 1;
    while x_start + 8 < gw_usize && roof_y[x_start] >= (gh * 82) / 100 {
        x_start += 1;
    }
    while x_end > x_start + 8 && roof_y[x_end] >= (gh * 82) / 100 {
        x_end -= 1;
    }

    // Pick local peak cuts spaced at least `min_w` apart, and subdivide any span wider than `max_w`
    let min_w = ((gw as f32) * 0.042).round().max(12.0) as usize;
    let max_w = ((gw as f32) * 0.105).round().max(26.0) as usize;
    let mut cuts = vec![x_start, x_end];

    // Greedy peak picking for strong building boundaries
    let mut candidates: Vec<(usize, f32)> = (x_start + min_w..x_end.saturating_sub(min_w))
        .filter(|&x| {
            boundary_score[x] > 0.65
                && boundary_score[x] >= boundary_score[x - 1]
                && boundary_score[x] >= boundary_score[x + 1]
        })
        .map(|x| (x, boundary_score[x]))
        .collect();
    candidates.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));

    for (cx, _) in candidates {
        if cuts.len() >= 17 {
            break;
        }
        if cuts.iter().all(|&existing| existing.abs_diff(cx) >= min_w) {
            cuts.push(cx);
        }
    }
    cuts.sort_unstable();

    // Subdivide any remaining span wider than max_w at its best internal edge
    let mut changed = true;
    while changed && cuts.len() < 18 {
        changed = false;
        let mut add = None;
        for pair in cuts.windows(2) {
            let span = pair[1] - pair[0];
            if span > max_w {
                let lo = pair[0] + min_w;
                let hi = pair[1].saturating_sub(min_w);
                if hi > lo {
                    let best_x = (lo..=hi)
                        .max_by(|&a, &b| {
                            boundary_score[a]
                                .partial_cmp(&boundary_score[b])
                                .unwrap_or(std::cmp::Ordering::Equal)
                        })
                        .unwrap_or((pair[0] + pair[1]) / 2);
                    add = Some(best_x);
                    break;
                }
            }
        }
        if let Some(cx) = add {
            cuts.push(cx);
            cuts.sort_unstable();
            changed = true;
        }
    }

    // Convert intervals into 3D DetectedBuilding entries with staggered parallax depths
    let mut out = Vec::new();
    for (idx, pair) in cuts.windows(2).enumerate() {
        let x0 = pair[0] as u32;
        let x1 = pair[1] as u32;
        if x1 <= x0 + 6 {
            continue;
        }
        // Robust roofline = 15th percentile of roof_y across the building (preserves spires/crowns!)
        let mut ys: Vec<u32> = (x0..x1).map(|x| roof_y[x as usize]).collect();
        ys.sort_unstable();
        let y_top = ys[ys.len() / 8].min(gh.saturating_sub(24));
        let mut bs: Vec<u32> = (x0..x1).map(|x| base_y[x as usize]).collect();
        bs.sort_unstable();
        let y_bot = bs[(bs.len() * 3) / 4].clamp(y_top + 14, gh - 1);

        let height_frac = (y_bot - y_top) as f32 / gh.max(1) as f32;
        // Measure warm terracotta/orange foreground cue vs cool distant tower cue
        let mut warm_sum = 0.0f32;
        let mut px_n = 0.0f32;
        for y in (y_top + (y_bot - y_top) / 3)..y_bot {
            for x in x0..x1 {
                let p = grid.get_pixel(x, y).0;
                if !is_paper_or_transparent(p) {
                    warm_sum += (p[0] as f32 - p[2] as f32) / 255.0;
                    px_n += 1.0;
                }
            }
        }
        let warmth = warm_sum / px_n.max(1.0);

        // Staggered 3D depth STRICTLY in front of the parent sky_wash (negative relative depth!):
        // Tall landmark hero skyscrapers sit deeper (-0.06..-0.14), midtown blocks at (-0.15..-0.22),
        // and warm foreground terracotta/sienna blocks stand nearest (-0.23..-0.28)!
        let stagger = ((idx % 3) as f32 - 1.0) * 0.025;
        let depth = if height_frac > 0.56 {
            (-0.08 - (0.75 - height_frac).max(0.0) * 0.2 + stagger).clamp(-0.14, -0.05)
        } else if warmth > 0.08 || height_frac < 0.38 {
            (-0.25 + stagger).clamp(-0.28, -0.20)
        } else {
            (-0.17 + stagger).clamp(-0.22, -0.12)
        };

        let extrusion_ratio = if height_frac > 0.55 { 0.82 } else { 0.68 };
        let id = format!("building_{}", idx + 1);
        let label = if height_frac > 0.62 {
            format!("Hero Tower {}", idx + 1)
        } else if warmth > 0.09 {
            format!("Foreground Block {}", idx + 1)
        } else {
            format!("Midtown Building {}", idx + 1)
        };

        out.push(DetectedBuilding {
            id,
            label,
            x0,
            x1,
            y_top,
            y_bot,
            depth,
            extrusion_ratio,
        });
    }
    out
}

/// Build a TRUE 3D volumetric Brushwork dot-cloud painting (`x, y, z, c, a`) for a single building:
/// - Front facade (`z = -bd/2`): painted directly from the artist's real watercolor & ink pixels
/// - Left & right 3D side walls (`z = -bd/2 .. +bd/2`): sunlit & cool-shaded extruded watercolor sides
///   with subtle architectural floor/window rhythm
/// - 3D roof cap (`y = roof`, `z = -bd/2 .. +bd/2`): volumetric rooftop dots
/// - Subtle back-face corner ribs (`z = +bd/2`) for solid 3/4 orbit volume!
fn build_3d_extruded_building_painting(
    grid: &RgbaImage,
    roof_y: &[u32],
    b: &DetectedBuilding,
    dot_budget: usize,
    seed: u32,
) -> (Value, usize) {
    let bw = (b.x1 - b.x0).max(4);
    let bh = (b.y_bot - b.y_top).max(12);
    let scale = 200.0 / (bw as f32);
    let target_w = 200u32;
    let target_h = ((bh as f32) * scale).round().clamp(120.0, 900.0) as u32;
    // 3D depth in painting pixel units (front = -bd/2 nearer viewer, back = +bd/2 farther!)
    let bd = (target_w as f32 * b.extrusion_ratio).clamp(80.0, 210.0);

    // Extract a vivid local palette for this building + shaded side & roof variants
    let sub = image::imageops::crop_imm(grid, b.x0, b.y_top, bw, bh).to_image();
    let mut palette_rgb: Vec<[u8; 3]> = Vec::new();
    let base_hex = extract_palette_from_image(&DynamicImage::ImageRgba8(sub.clone()), 10);
    for h in &base_hex {
        if let Some(rgb) = parse_hex(h) {
            palette_rgb.push(rgb);
        }
    }
    if palette_rgb.is_empty() {
        palette_rgb.push([120, 145, 185]);
        palette_rgb.push([85, 102, 136]);
    }
    // Add shaded shadow-side variants + warm sunlit-side variants into this building's palette!
    let base_len = palette_rgb.len().min(6);
    for i in 0..base_len {
        let c = palette_rgb[i];
        // Cool shadowed 3D side wall tone
        palette_rgb.push([
            ((c[0] as f32) * 0.68) as u8,
            ((c[1] as f32) * 0.72) as u8,
            (((c[2] as f32) * 0.80) + 12.0).min(255.0) as u8,
        ]);
        // Warm sunlit 3D side wall / roof highlight tone
        palette_rgb.push([
            (((c[0] as f32) * 1.12) + 8.0).min(255.0) as u8,
            (((c[1] as f32) * 1.10) + 6.0).min(255.0) as u8,
            (((c[2] as f32) * 1.05) + 4.0).min(255.0) as u8,
        ]);
    }
    let palette_hex: Vec<String> = palette_rgb
        .iter()
        .map(|[r, g, b]| format!("#{r:02x}{g:02x}{b:02x}"))
        .collect();

    let mut hash_state = seed;
    let mut next_f = || -> f32 {
        hash_state = hash_state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (hash_state >> 16) as f32 / 65535.0
    };

    let mut xs: Vec<i32> = Vec::with_capacity(dot_budget);
    let mut ys: Vec<i32> = Vec::with_capacity(dot_budget);
    let mut zs: Vec<i32> = Vec::with_capacity(dot_budget);
    let mut cs: Vec<usize> = Vec::with_capacity(dot_budget);
    let mut as_vec: Vec<u32> = Vec::with_capacity(dot_budget);

    // 1. Collect front facade pixels (respecting actual roofline so spires & setbacks stay sharp!)
    let mut front_pts: Vec<(u32, u32, [u8; 3], u32)> = Vec::new();
    let mut left_edge_col: Vec<(u32, [u8; 3])> = Vec::new();
    let mut right_edge_col: Vec<(u32, [u8; 3])> = Vec::new();
    let mut roof_edge_row: Vec<(u32, u32, [u8; 3])> = Vec::new();

    for ly in 0..bh {
        let gy = b.y_top + ly;
        let mut row_first: Option<[u8; 3]> = None;
        let mut row_last: Option<[u8; 3]> = None;
        for lx in 0..bw {
            let gx = b.x0 + lx;
            if gy < roof_y[gx as usize].saturating_sub(1) {
                continue;
            }
            let p = grid.get_pixel(gx, gy).0;
            if is_paper_or_transparent(p) {
                continue;
            }
            let rgb = [p[0], p[1], p[2]];
            if row_first.is_none() {
                row_first = Some(rgb);
            }
            row_last = Some(rgb);
            // Architectural stroke orientation (predominantly vertical ink strokes + horizontal ledges)
            let l_left = pixel_lum(grid.get_pixel(gx.saturating_sub(1), gy).0);
            let l_right = pixel_lum(grid.get_pixel((gx + 1).min(grid.width() - 1), gy).0);
            let l_up = pixel_lum(grid.get_pixel(gx, gy.saturating_sub(1)).0);
            let l_down = pixel_lum(grid.get_pixel(gx, (gy + 1).min(grid.height() - 1)).0);
            let gx_s = l_right - l_left;
            let gy_s = l_down - l_up;
            let mag = (gx_s * gx_s + gy_s * gy_s).sqrt();
            let ang = if mag > 14.0 {
                ((-gx_s).atan2(gy_s).to_degrees().rem_euclid(180.0).round() as u32).min(179)
            } else {
                90
            };
            front_pts.push((lx, ly, rgb, ang));
        }
        if let Some(c) = row_first {
            left_edge_col.push((ly, c));
        }
        if let Some(c) = row_last {
            right_edge_col.push((ly, c));
        }
    }
    for lx in 0..bw {
        let gx = b.x0 + lx;
        let gy = roof_y[gx as usize].clamp(b.y_top, b.y_bot.saturating_sub(1));
        let p = grid.get_pixel(gx, gy).0;
        if !is_paper_or_transparent(p) {
            roof_edge_row.push((lx, gy.saturating_sub(b.y_top), [p[0], p[1], p[2]]));
        }
    }

    // Budget split: 56% real painted front facade, 17% sunlit side wall, 17% shaded side wall,
    // 7% 3D roof cap, 3% back corner depth ribs
    let front_budget = ((dot_budget * 56) / 100).min(front_pts.len().max(1));
    let side_each_budget = (dot_budget * 17) / 100;
    let roof_budget = (dot_budget * 7) / 100;
    let back_budget = dot_budget
        .saturating_sub(front_budget + side_each_budget * 2 + roof_budget);

    let sx = target_w as f32 / bw as f32;
    let sy = target_h as f32 / bh as f32;
    let z_front = (-bd * 0.5).round() as i32;
    let z_back = (bd * 0.5).round() as i32;

    // Emit front facade dots using stochastic sampling (eliminates scanline striping!)
    if !front_pts.is_empty() {
        for _ in 0..front_budget {
            let idx = ((next_f() * front_pts.len() as f32) as usize).min(front_pts.len() - 1);
            let (lx, ly, rgb, ang) = front_pts[idx];
            let px = ((lx as f32 + next_f()) * sx)
                .round()
                .clamp(1.0, (target_w - 1) as f32) as i32;
            let py = ((ly as f32 + next_f()) * sy)
                .round()
                .clamp(1.0, (target_h - 1) as f32) as i32;
            let pz = z_front + ((next_f() - 0.5) * 4.0).round() as i32;
            xs.push(px);
            ys.push(py);
            zs.push(pz);
            cs.push(nearest_rgb(rgb, &palette_rgb));
            as_vec.push(ang);
        }
    }

    // Emit 3D LEFT side wall (shaded cool shadow side, sweeping z from front to back!)
    if !left_edge_col.is_empty() {
        for _ in 0..side_each_budget {
            let pick = ((next_f() * left_edge_col.len() as f32) as usize).min(left_edge_col.len() - 1);
            let (ly, rgb) = left_edge_col[pick];
            let zt = next_f(); // 0 = front, 1 = back
            let py = ((ly as f32 + next_f()) * sy)
                .round()
                .clamp(1.0, (target_h - 1) as f32) as i32;
            let px = (2.0 + (next_f() - 0.5) * 3.0).round() as i32;
            let pz = (z_front as f32 + zt * bd).round() as i32;
            // Cool shadow shading deepens gently toward the back
            let shade = 0.72 - zt * 0.14;
            let shaded_rgb = [
                ((rgb[0] as f32) * shade) as u8,
                ((rgb[1] as f32) * (shade + 0.03)) as u8,
                (((rgb[2] as f32) * (shade + 0.10)) + 10.0).min(255.0) as u8,
            ];
            xs.push(px);
            ys.push(py);
            zs.push(pz);
            cs.push(nearest_rgb(shaded_rgb, &palette_rgb));
            as_vec.push(90);
        }
    }

    // Emit 3D RIGHT side wall (warm sunlit side, sweeping z from front to back!)
    if !right_edge_col.is_empty() {
        for _ in 0..side_each_budget {
            let pick = ((next_f() * right_edge_col.len() as f32) as usize).min(right_edge_col.len() - 1);
            let (ly, rgb) = right_edge_col[pick];
            let zt = next_f();
            let py = ((ly as f32 + next_f()) * sy)
                .round()
                .clamp(1.0, (target_h - 1) as f32) as i32;
            let px = ((target_w as f32 - 2.0) + (next_f() - 0.5) * 3.0).round() as i32;
            let pz = (z_front as f32 + zt * bd).round() as i32;
            let sun = 1.12 - zt * 0.16;
            let lit_rgb = [
                (((rgb[0] as f32) * sun) + 8.0).min(255.0) as u8,
                (((rgb[1] as f32) * sun) + 5.0).min(255.0) as u8,
                (((rgb[2] as f32) * (sun - 0.04)) + 2.0).min(255.0) as u8,
            ];
            xs.push(px);
            ys.push(py);
            zs.push(pz);
            cs.push(nearest_rgb(lit_rgb, &palette_rgb));
            as_vec.push(90);
        }
    }

    // Emit 3D ROOF CAP (extruding actual roofline backward along z!)
    if !roof_edge_row.is_empty() {
        for _ in 0..roof_budget {
            let pick = ((next_f() * roof_edge_row.len() as f32) as usize).min(roof_edge_row.len() - 1);
            let (lx, ly, rgb) = roof_edge_row[pick];
            let zt = next_f();
            let px = ((lx as f32 + next_f()) * sx)
                .round()
                .clamp(1.0, (target_w - 1) as f32) as i32;
            let py = ((ly as f32 + 0.5) * sy)
                .round()
                .clamp(1.0, (target_h - 1) as f32) as i32;
            let pz = (z_front as f32 + zt * bd).round() as i32;
            let roof_rgb = [
                (((rgb[0] as f32) * 1.06) + 10.0).min(255.0) as u8,
                (((rgb[1] as f32) * 1.08) + 10.0).min(255.0) as u8,
                (((rgb[2] as f32) * 1.12) + 12.0).min(255.0) as u8,
            ];
            xs.push(px);
            ys.push(py);
            zs.push(pz);
            cs.push(nearest_rgb(roof_rgb, &palette_rgb));
            as_vec.push(0);
        }
    }

    // Emit subtle BACK-FACE vertical depth ribs (z = +bd/2) for 3D solidity
    if !left_edge_col.is_empty() {
        for i in 0..back_budget {
            let is_left = i % 2 == 0;
            let col = if is_left || right_edge_col.is_empty() {
                &left_edge_col
            } else {
                &right_edge_col
            };
            let pick = ((next_f() * col.len() as f32) as usize).min(col.len() - 1);
            let (ly, rgb) = col[pick];
            let px = if is_left { 3 } else { target_w as i32 - 3 };
            let py = ((ly as f32 + next_f()) * sy)
                .round()
                .clamp(1.0, (target_h - 1) as f32) as i32;
            let back_rgb = [
                ((rgb[0] as f32) * 0.58) as u8,
                ((rgb[1] as f32) * 0.62) as u8,
                ((rgb[2] as f32) * 0.72) as u8,
            ];
            xs.push(px);
            ys.push(py);
            zs.push(z_back);
            cs.push(nearest_rgb(back_rgb, &palette_rgb));
            as_vec.push(90);
        }
    }

    let count = xs.len();
    let val = json!({
        "picture": format!("skyline.{}", b.id),
        "width": target_w,
        "height": target_h,
        "painted": 0.48,
        "palette": palette_hex,
        "x": xs,
        "y": ys,
        "z": zs,
        "c": cs,
        "a": as_vec,
    });
    (val, count)
}

/// Build the distant pastel watercolor sky wash painting (soft cloud dots extending smoothly behind
/// the towers so 3D camera orbit never exposes background holes).
fn build_sky_wash_painting(grid: &RgbaImage, roof_y: &[u32], dot_budget: usize) -> Value {
    let (gw, gh) = grid.dimensions();
    let target_w = 640u32;
    let target_h = ((target_w as f32) * (gh as f32 / gw.max(1) as f32))
        .round()
        .max(180.0) as u32;

    let mut sky_pts: Vec<(u32, u32, [u8; 3])> = Vec::new();
    let mut sky_colors: Vec<[u8; 3]> = Vec::new();
    for y in 0..((gh * 78) / 100) {
        for x in 0..gw {
            let p = grid.get_pixel(x, y).0;
            if is_paper_or_transparent(p) {
                continue;
            }
            if y <= roof_y[x as usize] + 4 && pixel_lum(p) > 180.0 {
                let rgb = [p[0], p[1], p[2]];
                sky_pts.push((x, y, rgb));
                if sky_colors.len() < 4096 {
                    sky_colors.push(rgb);
                }
            }
        }
    }

    // Build a clean 8-color pastel sky palette
    let mut pal_rgb: Vec<[u8; 3]> = vec![
        [182, 214, 238],
        [204, 198, 232],
        [235, 228, 206],
        [164, 204, 232],
    ];
    if !sky_colors.is_empty() {
        pal_rgb.clear();
        let step = (sky_colors.len() / 24).max(1);
        for c in sky_colors.iter().step_by(step) {
            let far = !pal_rgb.iter().any(|p| {
                let dr = c[0] as i32 - p[0] as i32;
                let dg = c[1] as i32 - p[1] as i32;
                let db = c[2] as i32 - p[2] as i32;
                dr * dr + dg * dg + db * db < 28 * 28
            });
            if far {
                pal_rgb.push(*c);
                if pal_rgb.len() >= 8 {
                    break;
                }
            }
        }
        if pal_rgb.is_empty() {
            pal_rgb.push(sky_colors[0]);
        }
    }
    let pal_hex: Vec<String> = pal_rgb
        .iter()
        .map(|[r, g, b]| format!("#{r:02x}{g:02x}{b:02x}"))
        .collect();

    let mut xs = Vec::with_capacity(dot_budget);
    let mut ys = Vec::with_capacity(dot_budget);
    let mut cs = Vec::with_capacity(dot_budget);
    let sx = target_w as f32 / gw as f32;
    let sy = target_h as f32 / gh as f32;
    let mut h_state = 0x517c_c1b7u32;
    let mut next_f = || -> f32 {
        h_state = h_state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (h_state >> 16) as f32 / 65535.0
    };

    if !sky_pts.is_empty() {
        // 75% sampled directly from the painted watercolor sky clouds + 25% soft fill behind towers
        let direct_n = ((dot_budget * 75) / 100).min(sky_pts.len());
        let stride = (sky_pts.len() as f64 / direct_n.max(1) as f64).max(1.0);
        for i in 0..direct_n {
            let idx = ((i as f64) * stride).floor() as usize;
            if let Some(&(gx, gy, rgb)) = sky_pts.get(idx) {
                xs.push(((gx as f32 + next_f() * 1.4) * sx).round().clamp(2.0, (target_w - 2) as f32) as u32);
                ys.push(((gy as f32 + next_f() * 1.4) * sy).round().clamp(2.0, (target_h - 2) as f32) as u32);
                cs.push(nearest_rgb(rgb, &pal_rgb));
            }
        }
        let fill_n = dot_budget.saturating_sub(xs.len());
        for _ in 0..fill_n {
            let pick = ((next_f() * sky_pts.len() as f32) as usize).min(sky_pts.len() - 1);
            let (gx, _, rgb) = sky_pts[pick];
            let fx = ((gx as f32 + (next_f() - 0.5) * 24.0).clamp(1.0, (gw - 2) as f32) * sx) as u32;
            let fy = ((0.18 + next_f() * 0.52) * target_h as f32) as u32;
            xs.push(fx);
            ys.push(fy);
            cs.push(nearest_rgb(rgb, &pal_rgb));
        }
    }

    json!({
        "picture": "skyline.sky_wash",
        "width": target_w,
        "height": target_h,
        "painted": 0.36,
        "palette": pal_hex,
        "x": xs,
        "y": ys,
        "c": cs,
    })
}

/// Build the organic watercolor foliage & foreground ground-wash layer along the bottom of the skyline.
fn build_foliage_base_painting(
    grid: &RgbaImage,
    base_y: &[u32],
    dot_budget: usize,
) -> (Value, usize) {
    let (gw, gh) = grid.dimensions();
    let y_start = (gh * 68) / 100;
    let band_h = (gh - y_start).max(16);
    let target_w = 640u32;
    let target_h = ((target_w as f32) * (band_h as f32 / gw.max(1) as f32))
        .round()
        .max(64.0) as u32;

    let mut pts: Vec<(u32, u32, [u8; 3])> = Vec::new();
    for y in y_start..gh {
        for x in 0..gw {
            if y < base_y[x as usize].saturating_sub(8) {
                continue;
            }
            let p = grid.get_pixel(x, y).0;
            if is_paper_or_transparent(p) {
                continue;
            }
            pts.push((x, y - y_start, [p[0], p[1], p[2]]));
        }
    }
    if pts.is_empty() {
        return (json!({}), 0);
    }

    let sub = image::imageops::crop_imm(grid, 0, y_start, gw, band_h).to_image();
    let pal_hex = extract_palette_from_image(&DynamicImage::ImageRgba8(sub), 10);
    let pal_rgb: Vec<[u8; 3]> = pal_hex
        .iter()
        .filter_map(|h| parse_hex(h))
        .collect();
    if pal_rgb.is_empty() {
        return (json!({}), 0);
    }

    let limit = dot_budget.min(pts.len());
    let stride = (pts.len() as f64 / limit.max(1) as f64).max(1.0);
    let sx = target_w as f32 / gw as f32;
    let sy = target_h as f32 / band_h as f32;
    let mut xs = Vec::with_capacity(limit);
    let mut ys = Vec::with_capacity(limit);
    let mut zs = Vec::with_capacity(limit);
    let mut cs = Vec::with_capacity(limit);
    let mut h_state = 0x243f_6a88u32;
    let mut next_f = || -> f32 {
        h_state = h_state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (h_state >> 16) as f32 / 65535.0
    };

    for i in 0..limit {
        let idx = ((i as f64) * stride).floor() as usize;
        if let Some(&(gx, ly, rgb)) = pts.get(idx) {
            xs.push(((gx as f32 + next_f()) * sx).round().clamp(2.0, (target_w - 2) as f32) as u32);
            ys.push(((ly as f32 + next_f()) * sy).round().clamp(2.0, (target_h - 2) as f32) as u32);
            zs.push(((next_f() - 0.5) * 28.0).round() as i32);
            cs.push(nearest_rgb(rgb, &pal_rgb));
        }
    }

    let count = xs.len();
    let val = json!({
        "picture": "skyline.foliage_base",
        "width": target_w,
        "height": target_h,
        "painted": 0.44,
        "palette": pal_hex,
        "x": xs,
        "y": ys,
        "z": zs,
        "c": cs,
    });
    (val, count)
}

fn synthesize_abstract(
    req: &SynthesisRequest,
    host: &dyn SynthesisHost,
) -> Result<EngineSynthesisResult, String> {
    let steps = vec![
        "Extracting palette into theme.pc".to_string(),
        "Composing 3D particle sculpture".to_string(),
        "Launching Brushwork stage".to_string(),
    ];
    let emit = |idx: usize, frac: f32, detail: &str| {
        host.report_progress(SynthesisProgress {
            run_id: req.run_id.clone(),
            target_id: "dotwork/brushwork".to_string(),
            style_id: req.style_id.clone(),
            style_label: "3D Particle Sculpture".to_string(),
            step_index: idx,
            total_steps: steps.len(),
            steps: steps.clone(),
            label: steps[idx].clone(),
            detail: Some(detail.to_string()),
            fraction: frac,
            preview_data_url: None,
        });
    };

    emit(0, 0.2, "Deriving color tokens");
    let (mut pc_files, mut pc_entries) = init_theme_pc(&req.title, &req.sources);
    let palette = merged_project_palette(&req.sources);

    emit(1, 0.65, "Generating spiral galaxy & wind vortex");
    let book = json!({
        "title": req.title,
        "entities": {
            "sky": {
                "label": "Atmosphere",
                "dots": 2400,
                "forms": {
                    "main": {
                        "painting": { "shape": "flock", "dots": 2400, "colours": palette.iter().take(4).cloned().collect::<Vec<_>>() },
                        "flows": [{ "kind": "wander", "far": 0.015, "duration": 12 }]
                    }
                }
            },
            "galaxy": {
                "label": "Spiral Sculpture",
                "dots": 4800,
                "forms": {
                    "main": {
                        "painting": { "shape": "galaxy", "dots": 4800, "colours": palette },
                        "spin": { "duration": 26, "reverse": false },
                        "flows": [{ "kind": "orbit", "duration": 22, "far": 0.06 }]
                    }
                }
            },
            "vortex": {
                "label": "Wind Vortex",
                "dots": 4200,
                "forms": {
                    "main": {
                        "painting": { "shape": "whirlwind", "dots": 4200, "colours": palette },
                        "spin": { "duration": 16, "reverse": false }
                    }
                }
            }
        },
        "scenes": [
            {
                "name": "Spiral Sculpture",
                "holds": {
                    "sky": { "as": "main", "at": [0, 0], "size": 1.0 },
                    "galaxy": { "as": "main", "at": [0, 0], "size": 0.84 }
                }
            },
            {
                "name": "Wind Vortex",
                "holds": {
                    "sky": { "as": "main", "at": [0, 0], "size": 1.0 },
                    "vortex": { "as": "main", "at": [0, 0], "size": 0.82 }
                }
            }
        ]
    });

    let pc_src = format!(
        "target dotwork/brushwork\n\nimport \"./theme.pc\" as theme\n\npublic component SpiralSculpture {{\n  render Entity(kind: \"galaxy\") {{\n    style {{\n      ink: var(theme.ink)\n      core: var(theme.hot2)\n      spin: {{ duration: 26 }}\n    }}\n  }}\n}}\n\npublic component ProjectBook {{\n  render Book(name: \"{}\") {{\n    Scene(name: \"Spiral Sculpture\") {{\n      SpiralSculpture(id: \"galaxy\", at: [0, 0], size: 0.84)\n    }}\n  }}\n}}\n",
        req.title.replace('"', "'")
    );
    pc_files.insert("brushwork.pc".to_string(), pc_src);
    pc_entries.push(PcEntrypoint {
        id: "brushwork".to_string(),
        path: "brushwork.pc".to_string(),
        target: "dotwork/brushwork".to_string(),
        label: "3D Particle Sculpture".to_string(),
        active: true,
    });
    let book_bytes = serde_json::to_vec(&book).map_err(|e| e.to_string())?;
    emit(2, 1.0, "3D Particle Sculpture ready");

    Ok(EngineSynthesisResult {
        output: SynthesizedOutput {
            style_id: "brushwork-abstract".to_string(),
            engine: "particle".to_string(),
            render_module_id: None,
            pc_files,
            pc_entries,
            book_json: Some(book_bytes),
            preview_png: None,
            summary: "Created a 2-scene 3D painterly sculpture using the colors from your media.".to_string(),
            quick_replies: vec![],
            staged_variations: vec![],
        },
        derived_updates: vec![],
    })
}

fn sanitize_ident(raw: &str, fallback: &str) -> String {
    let mut s: String = raw
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '_' })
        .collect();
    while s.starts_with('_') || s.chars().next().is_some_and(|c| c.is_ascii_digit()) {
        s.remove(0);
    }
    if s.is_empty() {
        fallback.to_string()
    } else {
        s
    }
}

fn to_pascal_ident(raw: &str, fallback: &str) -> String {
    let mut out = String::new();
    for part in raw.split('_').filter(|p| !p.is_empty()) {
        let mut chars = part.chars();
        if let Some(first) = chars.next() {
            out.push(first.to_ascii_uppercase());
            out.extend(chars);
        }
    }
    if out.is_empty() || !out.chars().next().is_some_and(|c| c.is_ascii_alphabetic()) {
        fallback.to_string()
    } else {
        out
    }
}

fn parse_hex(hex: &str) -> Option<[u8; 3]> {
    let clean = hex.trim().strip_prefix('#')?;
    if !clean.is_ascii() || clean.len() < 6 {
        return None;
    }
    Some([
        u8::from_str_radix(&clean[0..2], 16).ok()?,
        u8::from_str_radix(&clean[2..4], 16).ok()?,
        u8::from_str_radix(&clean[4..6], 16).ok()?,
    ])
}

fn nearest_rgb(rgb: [u8; 3], pal: &[[u8; 3]]) -> usize {
    let mut best_i = 0;
    let mut best_d = i32::MAX;
    for (i, p) in pal.iter().enumerate() {
        let dr = rgb[0] as i32 - p[0] as i32;
        let dg = rgb[1] as i32 - p[1] as i32;
        let db = rgb[2] as i32 - p[2] as i32;
        let d = dr * dr + dg * dg + db * db;
        if d < best_d {
            best_d = d;
            best_i = i;
        }
    }
    best_i
}

fn round4(v: f64) -> f64 {
    (v * 10000.0).round() / 10000.0
}

// ---------------------------------------------------------------------------
// Rough Sketch / Doodle Detection + Up-Front Feeling Inference & Illustration
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
struct SketchMotion {
    kind: String,
    direction: [f32; 2],
    strength: f32,
    has_diagram_arrows: bool,
    note: Option<String>,
}

#[derive(Debug, Clone)]
struct SketchArtPlan {
    interpretation: String,
    feeling: String,
    illustration_prompt: String,
    chat_note: Option<String>,
    follow_up_question: Option<String>,
    quick_replies: Vec<QuickReplyOption>,
    motion: Option<SketchMotion>,
}

fn infer_motion_from_text(direction: Option<&str>) -> Option<SketchMotion> {
    let text = direction?.trim();
    if text.is_empty() {
        return None;
    }
    let lower = text.to_ascii_lowercase();
    let dx = if lower.contains("left") && !lower.contains("left to right") && !lower.contains("left-to-right") {
        -1.0
    } else {
        1.0
    };
    if lower.contains("wind") || lower.contains("breeze") || lower.contains("gust") || lower.contains("blow") {
        return Some(SketchMotion {
            kind: "wind".to_string(),
            direction: [dx, -0.08],
            strength: if lower.contains("gust") || lower.contains("storm") { 0.85 } else { 0.55 },
            has_diagram_arrows: true,
            note: Some(if dx > 0.0 {
                "Added a live breeze sweeping particles from left to right.".to_string()
            } else {
                "Added a live breeze sweeping particles from right to left.".to_string()
            }),
        });
    }
    if lower.contains("walk") || lower.contains("stride") || lower.contains("march") || lower.contains("stroll") {
        return Some(SketchMotion {
            kind: "walk".to_string(),
            direction: [dx, 0.0],
            strength: 0.6,
            has_diagram_arrows: false,
            note: Some("Added a rhythmic walking bob and forward lean.".to_string()),
        });
    }
    if lower.contains("orbit") || lower.contains("swirl") || lower.contains("spin") || lower.contains("revolve") {
        return Some(SketchMotion {
            kind: "orbit".to_string(),
            direction: [0.0, 0.0],
            strength: 0.65,
            has_diagram_arrows: true,
            note: Some("Added gentle orbital motion and revolving particle trails.".to_string()),
        });
    }
    if lower.contains("rise") || lower.contains("float") || lower.contains("lantern") || lower.contains("bloom") || lower.contains("sparkle") {
        return Some(SketchMotion {
            kind: "rise".to_string(),
            direction: [0.05, -1.0],
            strength: 0.6,
            has_diagram_arrows: false,
            note: Some("Added buoyant upward drifting motes rising gently through the scene.".to_string()),
        });
    }
    if lower.contains("wave") || lower.contains("water") || lower.contains("sail") || lower.contains("ocean") {
        return Some(SketchMotion {
            kind: "wave".to_string(),
            direction: [dx, 0.0],
            strength: 0.55,
            has_diagram_arrows: false,
            note: Some("Added rolling wave swell and gentle rocking motion.".to_string()),
        });
    }
    if lower.contains("pulse") || lower.contains("breath") || lower.contains("glow") {
        return Some(SketchMotion {
            kind: "pulse".to_string(),
            direction: [0.0, 0.0],
            strength: 0.5,
            has_diagram_arrows: false,
            note: Some("Added soft breathing pulse motion.".to_string()),
        });
    }
    None
}

fn apply_inferred_motion_to_form(
    form: &mut Map<String, Value>,
    flows: &mut Vec<Value>,
    motion: &SketchMotion,
    motion_scale: f32,
) {
    let s = (motion.strength.clamp(0.2, 1.0) * motion_scale).clamp(0.2, 1.4);
    match motion.kind.as_str() {
        "wind" => {
            flows.push(json!({
                "kind": "wave",
                "far": 0.006 * s,
                "duration": (4.2 / s).clamp(2.2, 8.0),
                "along": [motion.direction[0], motion.direction[1]]
            }));
            flows.push(json!({
                "kind": "gust",
                "far": 0.008 * s,
                "duration": (5.5 / s).clamp(2.8, 9.0),
                "reverse": motion.direction[0] < 0.0
            }));
        }
        "walk" => {
            form.insert(
                "swing".to_string(),
                json!({
                    "about": [0.0, 0.36],
                    "angle": 0.075 * s,
                    "duration": (1.45 / s).clamp(0.85, 2.4),
                    "power": 0.25
                }),
            );
        }
        "orbit" => {
            form.insert(
                "spin".to_string(),
                json!({
                    "duration": (18.0 / s).clamp(8.0, 32.0),
                    "axis": [0, 0, 1]
                }),
            );
            flows.push(json!({
                "kind": "orbit",
                "far": 0.012 * s,
                "duration": (9.0 / s).clamp(4.5, 16.0)
            }));
        }
        "rise" => {
            flows.push(json!({
                "kind": "pulse",
                "far": 0.005 * s,
                "duration": (4.8 / s).clamp(2.5, 8.0)
            }));
        }
        "wave" => {
            form.insert(
                "swing".to_string(),
                json!({
                    "about": [0.0, 0.28],
                    "angle": 0.055 * s,
                    "duration": (3.8 / s).clamp(2.2, 6.5)
                }),
            );
            flows.push(json!({
                "kind": "wave",
                "far": 0.008 * s,
                "duration": (5.2 / s).clamp(2.8, 9.0)
            }));
        }
        "pulse" => {
            flows.push(json!({
                "kind": "pulse",
                "far": 0.008 * s,
                "duration": (3.8 / s).clamp(2.0, 7.0)
            }));
        }
        _ => {}
    }
}

fn build_motion_stream_entity(
    motion: &SketchMotion,
    accent: &str,
    idx: usize,
) -> Option<(String, Value, Value)> {
    match motion.kind.as_str() {
        "wind" => {
            let sid = format!("wind_stream_{}", idx + 1);
            let left_to_right = motion.direction[0] >= 0.0;
            let (x0, x1) = if left_to_right { (-0.48, 0.48) } else { (0.48, -0.48) };
            let dy = (motion.direction[1] * 0.14).clamp(-0.18, 0.18);
            let ent = json!({
                "label": "Wind Breeze",
                "dots": 950,
                "forms": {
                    "main": {
                        "arrow": {
                            "path": [[x0, -0.18], [0.0, -0.22 + dy], [x1, -0.16 + dy]],
                            "width": 0.14,
                            "loop": true,
                            "pace": (0.28 + motion.strength * 0.25).clamp(0.22, 0.62),
                            "size": 0.9,
                            "opacity": 0.48,
                            "palette": ["#f7f2e4", accent, "#dce9f5"]
                        }
                    }
                }
            });
            Some((sid, ent, json!({ "as": "main", "at": [0, 0], "size": 1.0 })))
        }
        "rise" => {
            let sid = format!("rising_motes_{}", idx + 1);
            let ent = json!({
                "label": "Rising Glow",
                "dots": 700,
                "forms": {
                    "main": {
                        "arrow": {
                            "path": [[0.0, 0.36], [0.04, 0.0], [-0.02, -0.42]],
                            "width": 0.32,
                            "loop": true,
                            "pace": (0.14 + motion.strength * 0.14).clamp(0.12, 0.36),
                            "size": 0.95,
                            "opacity": 0.56,
                            "palette": ["#f7e29c", accent, "#fff5d4"]
                        }
                    }
                }
            });
            Some((sid, ent, json!({ "as": "main", "at": [0, 0], "size": 1.0 })))
        }
        _ => None,
    }
}

fn build_sketch_variation_proposals(
    art_direction: Option<&str>,
    is_dark: bool,
    plan: Option<&SketchArtPlan>,
) -> Vec<crate::observe::VariationProposal> {
    use crate::designer::DesignerPatch;
    use crate::observe::VariationProposal;

    let mut p1 = DesignerPatch::default();
    p1.set_params.insert("style.look".to_string(), json!("brushed"));
    p1.set_params.insert("style.fat".to_string(), json!(2.2));
    p1.set_params.insert("style.vivid".to_string(), json!(1.15));
    p1.set_params.insert("style.painterly".to_string(), json!(0.75));

    let mut p2 = DesignerPatch::default();
    p2.set_params.insert("style.look".to_string(), json!("watercolour"));
    p2.set_params.insert("style.wideBy".to_string(), json!(1.45));
    p2.set_params.insert("style.vivid".to_string(), json!(1.08));
    p2.set_params.insert("style.painterly".to_string(), json!(0.55));

    let lower = art_direction.unwrap_or("").to_ascii_lowercase();
    let interp = plan.map(|p| p.interpretation.as_str()).unwrap_or("dress_up");
    let (third_label, third_rationale, third_look, third_vivid, third_fat) = if is_dark
        || lower.contains("night")
        || lower.contains("moon")
        || lower.contains("lantern")
        || lower.contains("dream")
        || interp == "kinetic_diagram"
    {
        (
            "Luminous Glow",
            "Soft atmospheric halo & radiant particles",
            if is_dark { "moonlight" } else { "luminous" },
            1.35,
            1.6,
        )
    } else if lower.contains("minimal") || lower.contains("ink") || lower.contains("poster") {
        (
            "Crisp Ink & Paper",
            "Fine calligraphic nib strokes on textured paper",
            "ink",
            1.0,
            1.2,
        )
    } else {
        (
            "Soft Chalk Pastel",
            "Tactile dry-chalk grain with warm storybook tooth",
            "chalk",
            1.18,
            2.0,
        )
    };
    let mut p3 = DesignerPatch::default();
    p3.set_params.insert("style.look".to_string(), json!(third_look));
    p3.set_params.insert("style.vivid".to_string(), json!(third_vivid));
    p3.set_params.insert("style.fat".to_string(), json!(third_fat));

    vec![
        VariationProposal {
            id: "take-gouache".to_string(),
            label: "Painterly Gouache".to_string(),
            rationale: "Rich bristled brushwork with warm studio texture".to_string(),
            target_scope: None,
            patch: p1,
            pc_ops: Vec::new(),
            code_writes: std::collections::BTreeMap::new(),
            asset_writes: std::collections::BTreeMap::new(),
            private: false,
            base_rev: None,
            thread_id: None,
            tx_group_id: None,
            status: "pending".to_string(),
            origin: "ai".to_string(),
            preview_data_url: None,
        },
        VariationProposal {
            id: "take-watercolour".to_string(),
            label: "Airy Watercolour".to_string(),
            rationale: "Soft translucent washes that let the motion breathe".to_string(),
            target_scope: None,
            patch: p2,
            pc_ops: Vec::new(),
            code_writes: std::collections::BTreeMap::new(),
            asset_writes: std::collections::BTreeMap::new(),
            private: false,
            base_rev: None,
            thread_id: None,
            tx_group_id: None,
            status: "pending".to_string(),
            origin: "ai".to_string(),
            preview_data_url: None,
        },
        VariationProposal {
            id: "take-atmosphere".to_string(),
            label: third_label.to_string(),
            rationale: third_rationale.to_string(),
            target_scope: None,
            patch: p3,
            pc_ops: Vec::new(),
            code_writes: std::collections::BTreeMap::new(),
            asset_writes: std::collections::BTreeMap::new(),
            private: false,
            base_rev: None,
            thread_id: None,
            tx_group_id: None,
            status: "pending".to_string(),
            origin: "ai".to_string(),
            preview_data_url: None,
        },
    ]
}

fn direction_requests_minimal_ink(direction: &str) -> bool {
    let lower = direction.to_ascii_lowercase();
    lower.contains("minimal ink")
        || lower.contains("minimal dotwork")
        || lower.contains("keep my ink")
        || lower.contains("keep my lines")
        || lower.contains("raw sketch")
        || lower.contains("just my lines")
        || lower.contains("minimalist ink")
}

fn default_sketch_quick_replies(interpretation: &str) -> Vec<QuickReplyOption> {
    if interpretation == "reimagine" {
        vec![
            QuickReplyOption {
                label: "Dreamscape".to_string(),
                prompt: "Reimagine this as a lush, glowing painterly dreamscape with soft atmospheric light and rich depth".to_string(),
            },
            QuickReplyOption {
                label: "Oil painting".to_string(),
                prompt: "Paint this as a rich, tactile oil painting with warm brushwork and natural proportions".to_string(),
            },
            QuickReplyOption {
                label: "Storybook gouache".to_string(),
                prompt: "Illustrate this as a warm whimsical storybook gouache scene with real expressive characters and lush foliage".to_string(),
            },
            QuickReplyOption {
                label: "Minimal dotwork".to_string(),
                prompt: "Keep my ink lines minimal and clean on warm textured paper with delicate watercolor washes".to_string(),
            },
        ]
    } else {
        vec![
            QuickReplyOption {
                label: "Dress up (keep my shapes)".to_string(),
                prompt: "Dress up and shade my exact drawing cleanly in warm gouache without adding any extra outlines or face shapes".to_string(),
            },
            QuickReplyOption {
                label: "Dreamscape".to_string(),
                prompt: "Place this drawing in a lush, atmospheric storybook dreamscape with glowing warm light".to_string(),
            },
            QuickReplyOption {
                label: "Oil painting".to_string(),
                prompt: "Paint this as a rich textured oil painting with expressive brushwork and warm studio lighting".to_string(),
            },
            QuickReplyOption {
                label: "Minimal dotwork".to_string(),
                prompt: "Keep my ink lines minimal and clean on warm textured paper with delicate watercolor washes".to_string(),
            },
        ]
    }
}

/// Fast (<2ms) pixel heuristic to distinguish rough doodles & notebook/napkin sketches
/// (including photographed cream sketchbook paper with desk borders or 1-2 accent markers)
/// from finished full-color paintings or photographs.
pub fn detect_rough_sketch(img: &DynamicImage) -> bool {
    let small = img.resize(160, 160, FilterType::Triangle).to_rgba8();
    let (sw, sh) = small.dimensions();
    // Sample the interior 72% so wooden desks / book spines around photographed sketches don't skew stats
    let x0 = (sw as f32 * 0.14) as u32;
    let x1 = ((sw as f32 * 0.86) as u32).max(x0 + 1).min(sw);
    let y0 = (sh as f32 * 0.14) as u32;
    let y1 = ((sh as f32 * 0.86) as u32).max(y0 + 1).min(sh);
    let total = ((x1 - x0) * (y1 - y0)).max(1) as f32;

    let mut light_or_clear = 0u32;
    let mut dark_ink = 0u32;
    let mut mid_graphite = 0u32;
    let mut chromatic = 0u32;

    for y in y0..y1 {
        for x in x0..x1 {
            let [r, g, b, a] = small.get_pixel(x, y).0;
            if a < 28 {
                light_or_clear += 1;
                continue;
            }
            let max_c = r.max(g).max(b);
            let min_c = r.min(g).min(b);
            let spread = (max_c - min_c) as f32;
            let sat = if max_c > 0 { spread / max_c as f32 } else { 0.0 };
            let luma = 0.299 * r as f32 + 0.587 * g as f32 + 0.114 * b as f32;

            if luma >= 175.0 && sat <= 0.24 {
                light_or_clear += 1;
            } else if luma <= 120.0 && sat <= 0.28 {
                dark_ink += 1;
            } else if luma > 120.0 && luma < 175.0 && sat <= 0.24 {
                mid_graphite += 1;
            } else if sat >= 0.24 && luma > 24.0 && luma < 245.0 {
                chromatic += 1;
            }
        }
    }

    let light_ratio = light_or_clear as f32 / total;
    let ink_ratio = dark_ink as f32 / total;
    let graphite_ratio = (dark_ink + mid_graphite) as f32 / total;
    let chroma_ratio = chromatic as f32 / total;
    let paper_plus_ink = light_ratio + graphite_ratio;

    light_ratio >= 0.42
        && (0.005..=0.52).contains(&graphite_ratio)
        && ink_ratio >= 0.003
        && chroma_ratio <= 0.22
        && paper_plus_ink >= 0.72
}

fn default_sketch_illustration_prompt(feeling: &str) -> String {
    format!(
        "Transform this rough hand-drawn sketch into a rich, cleaned-up, full-color painted illustration \
         with a {feeling} feel. Preserve the artist's exact composition, pose, silhouette, proportions, \
         and playful spirit — turn rough stick elements (like stick trees, stick figures, shapes, or doodles) \
         into lush, believable painterly objects and expressive characters. Paint on a clean, uncluttered \
         soft warm-ivory backdrop with rich gouache/watercolor texture and natural shading. Omit any \
         handwritten margin notes or labels from the artwork itself."
    )
}

async fn try_infer_sketch_art_plan(
    host: &dyn SynthesisHost,
    src: &ProjectSourceItem,
    bytes: &[u8],
    art_direction: Option<&str>,
) -> Option<SketchArtPlan> {
    if !host.ai_capabilities().ready {
        return None;
    }
    let system_prompt = r#"You are a thoughtful, imaginative art director for Dotwork.
The user just dropped a rough hand-drawn doodle, notebook sketch, or motion diagram. Use your best artistic judgment to read BOTH their visual intent AND any motion narration cues:
1. "reimagine": Use when the sketch is SHORTHAND / SCENE BLOCKING (stick figures, landscapes, sailboats, hills, lanterns, rough thumbnails). Write an illustrationPrompt that turns rough blocking into a lush, full-color painted scene arranged in the artist's layout!
2. "dress_up": Use when the sketch is a SPECIFIC CHARACTER, CREATURE, OR OBJECT DESIGN (non-stick shapes, deliberate quirky proportions). Clean up, color, and shade ONLY what the artist drew — NEVER invent extra outlines or anatomy that aren't in the drawing.
3. "kinetic_diagram": Use when the sketch is an ABSTRACT KINETIC / PARTICLE / ORBIT / GRAPHIC POSTER composition (orbs, ribbons, wave bands, focal circles).
4. "storyboard": Use when the sketch shows a multi-step transformation (e.g. "1. calm -> 2. bloom"). Illustrate the culminating expressive moment cleanly without panel borders or step numbers.

CRITICAL — MOTION & ARROW NARRATION:
Look closely for hand-drawn directional arrows, curved wind lines, stride/motion lines behind feet, dotted lantern/sparkle trajectories, orbital arrows, wave lines, or handwritten words like "wind", "walk", "bloom", "calm".
- Set "motion.kind" to one of: "wind", "walk", "orbit", "rise", "wave", "pulse", or "still".
- Set "motion.direction" to normalized [dx, dy] (e.g. [1.0, 0.0] for left-to-right wind, [0.0, -1.0] for rising lanterns/petals).
- Set "motion.hasDiagramArrows": true whenever the sketch contains explanatory arrows or handwritten motion labels.
- ALWAYS instruct the illustrationPrompt to OMIT literal black arrows, dotted annotation lines, panel dividers, and handwritten notes/labels from the painted artwork — express that motion organically (billowing sails, leaning grass, warm glowing sparks) so Dotwork's live particle engine can animate the motion for real!

Also write:
- "chatNote": 1-2 short, warm plain-English sentences telling the artist what you saw, what motion you inferred (if any), and what you made (never mention SVG, JSON, shaders, or filenames).
- "followUpQuestion": 1 short conversational question asking about their intended feel or movement (e.g. "Want to lean into a warm storybook breeze or a moodier painterly look?"). Set to null ONLY if the artist already gave a very specific direction.
- "quickReplies": 4 short, distinct clickable direction options tailored to this sketch (each with a 1-3 word "label" and a vivid "prompt").

Return ONLY valid JSON:
{
  "interpretation": "reimagine" | "dress_up" | "kinetic_diagram" | "storyboard",
  "subject": "concise description of what is drawn",
  "handwrittenTitle": "optional title if handwritten notes exist, else null",
  "feeling": "2-5 evocative feeling words",
  "motion": {
    "kind": "wind" | "walk" | "orbit" | "rise" | "wave" | "pulse" | "still",
    "direction": [1.0, 0.0],
    "strength": 0.6,
    "hasDiagramArrows": true,
    "note": "I turned your wind arrows into a live breeze sweeping left to right."
  },
  "illustrationPrompt": "clear, decisive illustration prompt reflecting your chosen interpretation and omitting all literal diagram arrows/text",
  "chatNote": "1-2 warm plain-English sentences describing what you painted and how it moves",
  "followUpQuestion": "What feel or motion are you imagining?",
  "quickReplies": [
    { "label": "Dreamscape", "prompt": "..." },
    { "label": "Oil painting", "prompt": "..." },
    { "label": "Dress up", "prompt": "..." },
    { "label": "Minimal dotwork", "prompt": "..." }
  ]
}"#;

    let direction_note = art_direction
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|d| format!("User's requested style / direction: \"{d}\". Honor this closely."))
        .unwrap_or_else(|| {
            "No explicit style was given — use your best judgment for the first take, and ask what style they're looking for in followUpQuestion with 4 helpful quickReplies.".to_string()
        });
    let user_prompt = format!(
        "Inspect this rough sketch ({filename}) and return the JSON art plan.\n{direction_note}",
        filename = src.filename
    );

    let thumb_b64 = image::load_from_memory(bytes)
        .ok()
        .and_then(|img| {
            let resized = img.resize(512, 512, FilterType::Triangle);
            encode_rgba_png(&resized.to_rgba8()).map(|b| B64.encode(b))
        })
        .unwrap_or_else(|| B64.encode(bytes));

    let img_in = VisionImageInput {
        mime_type: "image/png".to_string(),
        data_base64: thumb_b64,
    };

    let val = host
        .ai_vision_json(system_prompt, &user_prompt, &[img_in])
        .await
        .ok()?;
    let interpretation = val
        .get("interpretation")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| matches!(*s, "reimagine" | "dress_up" | "kinetic_diagram" | "storyboard"))
        .unwrap_or("dress_up")
        .to_string();
    let feeling = val
        .get("feeling")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("warm whimsical storybook gouache")
        .to_string();
    let illustration_prompt = val
        .get("illustrationPrompt")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| default_sketch_illustration_prompt(&feeling));
    let chat_note = val
        .get("chatNote")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    let follow_up_question = val
        .get("followUpQuestion")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    let quick_replies: Vec<QuickReplyOption> = val
        .get("quickReplies")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .take(4)
                .filter_map(|item| {
                    let label = item.get("label").and_then(Value::as_str)?.trim();
                    let prompt = item.get("prompt").and_then(Value::as_str)?.trim();
                    if label.is_empty() || prompt.is_empty() {
                        None
                    } else {
                        Some(QuickReplyOption {
                            label: label.to_string(),
                            prompt: prompt.to_string(),
                        })
                    }
                })
                .collect()
        })
        .unwrap_or_default();

    let motion = val.get("motion").and_then(Value::as_object).and_then(|m| {
        let kind = m
            .get("kind")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|k| matches!(*k, "wind" | "walk" | "orbit" | "rise" | "wave" | "pulse" | "still"))?
            .to_string();
        if kind == "still" {
            return None;
        }
        let dir = m
            .get("direction")
            .and_then(Value::as_array)
            .filter(|a| a.len() >= 2)
            .map(|a| [
                a[0].as_f64().unwrap_or(1.0) as f32,
                a[1].as_f64().unwrap_or(0.0) as f32,
            ])
            .unwrap_or([1.0, 0.0]);
        let strength = m
            .get("strength")
            .and_then(Value::as_f64)
            .unwrap_or(0.6)
            .clamp(0.2, 1.0) as f32;
        let has_diagram_arrows = m
            .get("hasDiagramArrows")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let note = m
            .get("note")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        Some(SketchMotion {
            kind,
            direction: dir,
            strength,
            has_diagram_arrows,
            note,
        })
    });

    Some(SketchArtPlan {
        interpretation,
        feeling,
        illustration_prompt,
        chat_note,
        follow_up_question,
        quick_replies,
        motion,
    })
}

fn encode_rgba_png(rgba: &RgbaImage) -> Option<Vec<u8>> {
    let mut out = std::io::Cursor::new(Vec::new());
    DynamicImage::ImageRgba8(rgba.clone())
        .write_to(&mut out, image::ImageFormat::Png)
        .ok()?;
    Some(out.into_inner())
}

fn image_has_transparent_exterior(png_bytes: &[u8]) -> bool {
    let Ok(img) = image::load_from_memory(png_bytes) else {
        return false;
    };
    let rgba = img.to_rgba8();
    let (w, h) = rgba.dimensions();
    if w < 4 || h < 4 {
        return false;
    }
    let corners = [
        rgba.get_pixel(0, 0).0[3],
        rgba.get_pixel(w - 1, 0).0[3],
        rgba.get_pixel(0, h - 1).0[3],
        rgba.get_pixel(w - 1, h - 1).0[3],
    ];
    corners.iter().filter(|&&a| a < 24).count() >= 3
}

/// Offline / zero-key editorial ink-and-wash renderer for rough monochrome sketches:
/// 1. Extracts continuous ink intensity and applies subtle calligraphic nib bolding so thin
///    1-2px pen strokes stay crisp and unbroken through Brushwork's dot sampler.
/// 2. Flood-fills exterior paper from all four borders and identifies enclosed regions,
///    strictly filtering out tiny shapes (eyes, bubbles, smiles, letter loops) so only major
///    structural regions (hats, garments, bodies, canopies) receive a gentle watercolor wash.
/// 3. Harmonizes watercolor washes by vertical band (top / middle / lower) instead of random
///    component order so symmetric pairs (like left and right legs or sleeves) always match.
/// 4. On explicit dark/nocturne moods, renders luminous warm ivory chalk on deep indigo;
///    otherwise renders deep warm espresso-sumi ink suited for warm cotton paper (`#f6f1e6`).
fn render_clean_ink_sketch_locally(img: &DynamicImage, hints: &ArtDirectionHints) -> Vec<u8> {
    let resized = img.resize(512, 512, FilterType::Lanczos3).to_rgba8();
    let (w, h) = (resized.width() as usize, resized.height() as usize);
    let n = w * h;
    if n == 0 {
        return Vec::new();
    }

    // 1. Continuous ink intensity (0.0 = paper, 1.0 = full dark ink)
    let mut raw_ink = vec![0.0f32; n];
    for y in 0..h {
        for x in 0..w {
            let [r, g, b, a] = resized.get_pixel(x as u32, y as u32).0;
            if a < 28 {
                continue;
            }
            let luma = 0.299 * r as f32 + 0.587 * g as f32 + 0.114 * b as f32;
            let strength = ((218.0 - luma) / 155.0).clamp(0.0, 1.0) * (a as f32 / 255.0);
            raw_ink[y * w + x] = strength;
        }
    }

    // Gentle calligraphic nib bolding (3x3 weighted max) so 1-2px sketches stay bold and legible
    // when sampled onto Brushwork's dot grid.
    let mut bold_ink = vec![0.0f32; n];
    for y in 0..h {
        for x in 0..w {
            let mut best = raw_ink[y * w + x];
            for dy in -1isize..=1 {
                let ny = y as isize + dy;
                if ny < 0 || ny >= h as isize {
                    continue;
                }
                for dx in -1isize..=1 {
                    if dx == 0 && dy == 0 {
                        continue;
                    }
                    let nx = x as isize + dx;
                    if nx < 0 || nx >= w as isize {
                        continue;
                    }
                    let weight = if dx == 0 || dy == 0 { 0.58 } else { 0.34 };
                    let v = raw_ink[ny as usize * w + nx as usize] * weight;
                    if v > best {
                        best = v;
                    }
                }
            }
            bold_ink[y * w + x] = best;
        }
    }

    // 2. Flood-fill exterior paper using slightly dilated ink barrier so near-closed shapes seal
    let mut barrier = vec![false; n];
    for i in 0..n {
        barrier[i] = bold_ink[i] >= 0.28;
    }

    let mut exterior = vec![false; n];
    let mut queue = std::collections::VecDeque::new();
    for x in 0..w {
        for &y in &[0usize, h.saturating_sub(1)] {
            let idx = y * w + x;
            if !barrier[idx] && !exterior[idx] {
                exterior[idx] = true;
                queue.push_back((x, y));
            }
        }
    }
    for y in 0..h {
        for &x in &[0usize, w.saturating_sub(1)] {
            let idx = y * w + x;
            if !barrier[idx] && !exterior[idx] {
                exterior[idx] = true;
                queue.push_back((x, y));
            }
        }
    }
    while let Some((cx, cy)) = queue.pop_front() {
        let neighbors = [
            (cx.wrapping_sub(1), cy),
            (cx + 1, cy),
            (cx, cy.wrapping_sub(1)),
            (cx, cy + 1),
        ];
        for (nx, ny) in neighbors {
            if nx < w && ny < h {
                let nidx = ny * w + nx;
                if !barrier[nidx] && !exterior[nidx] {
                    exterior[nidx] = true;
                    queue.push_back((nx, ny));
                }
            }
        }
    }

    // 3. Connected components for enclosed interior regions + area & vertical centroid stats
    let mut region_id = vec![0u32; n];
    let mut region_areas: Vec<usize> = vec![0]; // 1-indexed
    let mut region_y_sum: Vec<usize> = vec![0];
    let mut next_region = 1u32;
    for y in 0..h {
        for x in 0..w {
            let idx = y * w + x;
            if !exterior[idx] && !barrier[idx] && region_id[idx] == 0 {
                let rid = next_region;
                next_region += 1;
                let mut area = 0usize;
                let mut y_sum = 0usize;
                region_id[idx] = rid;
                queue.push_back((x, y));
                while let Some((cx, cy)) = queue.pop_front() {
                    area += 1;
                    y_sum += cy;
                    let neighbors = [
                        (cx.wrapping_sub(1), cy),
                        (cx + 1, cy),
                        (cx, cy.wrapping_sub(1)),
                        (cx, cy + 1),
                    ];
                    for (nx, ny) in neighbors {
                        if nx < w && ny < h {
                            let nidx = ny * w + nx;
                            if !exterior[nidx] && !barrier[nidx] && region_id[nidx] == 0 {
                                region_id[nidx] = rid;
                                queue.push_back((nx, ny));
                            }
                        }
                    }
                }
                region_areas.push(area);
                region_y_sum.push(y_sum);
            }
        }
    }

    // Only wash structural shapes (>= ~0.19% of canvas area) so tiny eyes, bubbles,
    // and stray handwritten letter loops stay crisp paper + ink instead of blotchy fills!
    let min_wash_area = (n / 520).max(140);
    // Avoid filling a single gigantic full-page frame border if the artist drew a box around the page
    let max_wash_area = (n * 42) / 100;

    let is_dark = matches!(hints.mood_label.as_deref(), Some("nocturne" | "twilight"));
    let (top_wash, mid_wash, low_wash, ink_rgb): ([u8; 3], [u8; 3], [u8; 3], [u8; 3]) =
        match hints.mood_label.as_deref() {
            Some("nocturne") => (
                [88, 114, 166],  // moonlit slate-blue
                [122, 112, 162], // soft starlight violet
                [66, 94, 134],   // midnight sea wash
                [245, 235, 214], // luminous warm ivory chalk ink
            ),
            Some("twilight") => (
                [144, 108, 174], // dusk amethyst
                [198, 146, 136], // twilight rose
                [96, 114, 158],  // evening indigo
                [248, 238, 220], // luminous cream chalk ink
            ),
            Some("golden hour") => (
                [238, 176, 118], // warm sunset apricot
                [246, 224, 178], // honey cream
                [214, 162, 142], // terracotta blush
                [46, 32, 26],    // deep sepia umber ink
            ),
            _ => (
                [235, 168, 128], // warm storybook apricot-terracotta (hats, roofs, canopies)
                [243, 224, 184], // toasted dumpling honey-cream (bodies, trunks, mid shapes)
                [158, 184, 176], // muted storybook sage-slate (pants, boots, lower shapes)
                [34, 28, 30],    // rich espresso-sumi ink
            ),
        };

    // Determine vertical bounds of all ink so top/mid/lower wash bands adapt to the subject
    let mut ink_min_y = h;
    let mut ink_max_y = 0usize;
    for y in 0..h {
        for x in 0..w {
            if raw_ink[y * w + x] >= 0.35 {
                ink_min_y = ink_min_y.min(y);
                ink_max_y = ink_max_y.max(y);
            }
        }
    }
    let span_y = ink_max_y.saturating_sub(ink_min_y).max(1) as f32;

    let mut out = RgbaImage::new(w as u32, h as u32);
    for y in 0..h {
        for x in 0..w {
            let idx = y * w + x;
            let ink_s = bold_ink[idx];
            let rid = region_id[idx] as usize;
            let has_wash = rid > 0
                && region_areas[rid] >= min_wash_area
                && region_areas[rid] <= max_wash_area;

            let wash_px = if has_wash {
                let cy = region_y_sum[rid] as f32 / region_areas[rid].max(1) as f32;
                let rel_y = ((cy - ink_min_y as f32) / span_y).clamp(0.0, 1.0);
                let base = if rel_y < 0.36 {
                    top_wash
                } else if rel_y < 0.66 {
                    mid_wash
                } else {
                    low_wash
                };
                // Subtle sunlit watercolor gradient top-to-bottom + delicate paper warmth
                let shade = if is_dark {
                    0.86 + 0.22 * (1.0 - y as f32 / h.max(1) as f32)
                } else {
                    0.94 + 0.08 * (1.0 - y as f32 / h.max(1) as f32)
                };
                let wr = (base[0] as f32 * shade).clamp(0.0, 255.0);
                let wg = (base[1] as f32 * shade).clamp(0.0, 255.0);
                let wb = (base[2] as f32 * shade).clamp(0.0, 255.0);
                let wa = if is_dark { 175.0f32 } else { 218.0f32 };
                Some([wr, wg, wb, wa])
            } else {
                None
            };

            if ink_s >= 0.22 {
                let ink_alpha = ((ink_s - 0.16) / 0.68).clamp(0.0, 1.0);
                if let Some([wr, wg, wb, wa]) = wash_px {
                    // Alpha-composite crisp ink over the watercolor wash
                    let r = ink_rgb[0] as f32 * ink_alpha + wr * (1.0 - ink_alpha);
                    let g = ink_rgb[1] as f32 * ink_alpha + wg * (1.0 - ink_alpha);
                    let b = ink_rgb[2] as f32 * ink_alpha + wb * (1.0 - ink_alpha);
                    let a = (ink_alpha * 255.0).max(wa).clamp(0.0, 255.0) as u8;
                    out.put_pixel(x as u32, y as u32, image::Rgba([r as u8, g as u8, b as u8, a]));
                } else {
                    let a = (ink_alpha * 255.0).clamp(48.0, 255.0) as u8;
                    out.put_pixel(
                        x as u32,
                        y as u32,
                        image::Rgba([ink_rgb[0], ink_rgb[1], ink_rgb[2], a]),
                    );
                }
            } else if let Some([wr, wg, wb, wa]) = wash_px {
                out.put_pixel(
                    x as u32,
                    y as u32,
                    image::Rgba([wr as u8, wg as u8, wb as u8, wa as u8]),
                );
            } else {
                out.put_pixel(x as u32, y as u32, image::Rgba([0, 0, 0, 0]));
            }
        }
    }

    encode_rgba_png(&out).unwrap_or_default()
}

#[cfg(test)]
mod sketch_illustration_tests {
    use super::*;
    use crate::dotproj::{SourceRole, SourceStorage};
    use crate::synthesis::NullSynthesisHost;

    fn make_doodle_png() -> Vec<u8> {
        let mut img = RgbaImage::from_pixel(256, 256, image::Rgba([255, 255, 255, 255]));
        // Draw a pointy triangular hat + round dumpling body in black ink
        for t in 0..100 {
            let y = 30 + t;
            let xl = 128 - (t * 60) / 100;
            let xr = 128 + (t * 60) / 100;
            for dx in 0..3 {
                img.put_pixel((xl + dx) as u32, y as u32, image::Rgba([16, 16, 16, 255]));
                img.put_pixel((xr - dx) as u32, y as u32, image::Rgba([16, 16, 16, 255]));
            }
        }
        for x in 68..=188 {
            for dy in 0..3 {
                img.put_pixel(x, 130 + dy, image::Rgba([16, 16, 16, 255]));
            }
        }
        for deg in 0..360 {
            let rad = (deg as f32).to_radians();
            let x = (128.0 + rad.cos() * 36.0) as u32;
            let y = (182.0 + rad.sin() * 36.0) as u32;
            for dx in 0..3 {
                img.put_pixel(x + dx, y, image::Rgba([16, 16, 16, 255]));
            }
        }
        encode_rgba_png(&img).expect("encode doodle png")
    }

    #[tokio::test]
    async fn rough_doodle_is_detected_and_illustrated_into_brushwork() {
        let doodle_bytes = make_doodle_png();
        let decoded = image::load_from_memory(&doodle_bytes).expect("decode doodle");
        assert!(
            detect_rough_sketch(&decoded),
            "monochrome black-on-white doodle should be detected as rough sketch"
        );

        // Full-color vibrant painting should NOT be mistaken for a rough sketch
        let mut colorful = RgbaImage::new(160, 160);
        for (x, y, px) in colorful.enumerate_pixels_mut() {
            *px = image::Rgba([(x % 255) as u8, ((y * 2) % 255) as u8, 180, 255]);
        }
        assert!(
            !detect_rough_sketch(&DynamicImage::ImageRgba8(colorful)),
            "vivid full-color artwork should not trigger rough sketch detector"
        );

        let src_item = ProjectSourceItem {
            id: "src-doodle".to_string(),
            filename: "dumpling-ster.png".to_string(),
            media_type: "image/png".to_string(),
            sha256: "deadbeef".to_string(),
            bytes_len: doodle_bytes.len() as u64,
            storage: SourceStorage::Embedded,
            embedded_path: Some("raw/dumpling-ster.png".to_string()),
            external_path: None,
            width: Some(256),
            height: Some(256),
            duration_secs: None,
            palette: vec!["#ffffff".to_string(), "#101010".to_string()],
            role: SourceRole::Subject,
            note: None,
            added_at_ms: 0,
            derived: vec![],
        };
        let mut sources_files = BTreeMap::new();
        sources_files.insert("raw/dumpling-ster.png".to_string(), doodle_bytes);

        let req = SynthesisRequest {
            run_id: "run-doodle".to_string(),
            style_id: "brushwork-painting".to_string(),
            title: "Dumpling-ster".to_string(),
            art_direction: Some("warm cozy storybook".to_string()),
            sources: vec![src_item],
            sources_files,
        };
        let res = BrushworkSynthesizer
            .synthesize(&req, &NullSynthesisHost)
            .await
            .expect("synthesize rough doodle");
        assert!(
            res.derived_updates
                .iter()
                .any(|u| u.artifact.kind == "illustration"),
            "should emit an illustrated derived artifact for rough sketches"
        );
        assert!(
            res.output.summary.contains("rough sketch"),
            "summary should note sketch illustration: {}",
            res.output.summary
        );
        let book_val: Value =
            serde_json::from_slice(res.output.book_json.as_ref().expect("book_json")).expect("parse book");
        assert!(
            book_val.pointer("/look/bg").and_then(Value::as_str).is_some(),
            "rough sketch book should include warm paper look.bg: {book_val}"
        );
        let sky_colours = book_val
            .pointer("/entities/sky/forms/main/painting/colours")
            .and_then(Value::as_array)
            .expect("sky colours");
        assert!(
            !sky_colours.iter().any(|c| c.as_str() == Some("#0c1322")),
            "rough sketch on warm paper must not use dark navy sky backdrop"
        );
    }

    #[tokio::test]
    async fn doodle_motion_inference_and_three_live_chat_options() {
        let doodle_bytes = make_doodle_png();
        let src_item = ProjectSourceItem {
            id: "src-wind".to_string(),
            filename: "sailboat-wind.png".to_string(),
            media_type: "image/png".to_string(),
            sha256: "feedface".to_string(),
            bytes_len: doodle_bytes.len() as u64,
            storage: SourceStorage::Embedded,
            embedded_path: Some("raw/sailboat-wind.png".to_string()),
            external_path: None,
            width: Some(256),
            height: Some(256),
            duration_secs: None,
            palette: vec!["#ffffff".to_string(), "#101010".to_string()],
            role: SourceRole::Subject,
            note: None,
            added_at_ms: 0,
            derived: vec![],
        };
        let mut sources_files = BTreeMap::new();
        sources_files.insert("raw/sailboat-wind.png".to_string(), doodle_bytes);

        // Turn 0: initial drop without art direction -> asks clarifying question + quick replies, no premature staged options
        let turn0 = BrushworkSynthesizer
            .synthesize(
                &SynthesisRequest {
                    run_id: "run-0".to_string(),
                    style_id: "brushwork-painting".to_string(),
                    title: "Sailboat".to_string(),
                    art_direction: None,
                    sources: vec![src_item.clone()],
                    sources_files: sources_files.clone(),
                },
                &NullSynthesisHost,
            )
            .await
            .expect("turn 0");
        assert!(!turn0.output.quick_replies.is_empty(), "Turn 0 should offer clarifying quick replies");
        assert!(turn0.output.staged_variations.is_empty(), "Turn 0 should wait for user clarification before staging 3 takes");

        // Turn 1: user clarifies vibe + wind motion -> wires live wind_stream Arrow + gust flow AND stages 3 toggleable options!
        let turn1 = BrushworkSynthesizer
            .synthesize(
                &SynthesisRequest {
                    run_id: "run-1".to_string(),
                    style_id: "brushwork-painting".to_string(),
                    title: "Sailboat".to_string(),
                    art_direction: Some("Painterly dreamscape with wind sweeping left to right".to_string()),
                    sources: vec![src_item],
                    sources_files,
                },
                &NullSynthesisHost,
            )
            .await
            .expect("turn 1");
        assert_eq!(turn1.output.staged_variations.len(), 3, "Turn 1 should stage 3 live-toggleable options");
        let book_val: Value =
            serde_json::from_slice(turn1.output.book_json.as_ref().expect("book_json")).expect("parse");
        assert!(
            book_val.pointer("/entities/wind_stream_1/forms/main/arrow").is_some(),
            "inferred wind motion should emit live wind_stream_1 Arrow particle layer"
        );

        // If DOTWORK_DOODLES_DIR is set, verify ALL real generated sketchbook/napkin doodles are detected cleanly!
        if let Ok(dir) = std::env::var("DOTWORK_DOODLES_DIR") {
            let mut count = 0usize;
            for entry in std::fs::read_dir(&dir).expect("read DOTWORK_DOODLES_DIR") {
                let path = entry.expect("entry").path();
                if path.extension().and_then(|e| e.to_str()).is_some_and(|e| e == "jpg" || e == "png") {
                    let bytes = std::fs::read(&path).expect("read doodle");
                    let img = image::load_from_memory(&bytes).expect("decode doodle");
                    let detected = detect_rough_sketch(&img);
                    assert!(
                        detected,
                        "Expected real doodle {:?} to be detected as rough sketch!",
                        path.file_name()
                    );
                    count += 1;
                }
            }
            assert!(count >= 6, "expected at least 6 real test doodles, found {count}");
        }
    }
}
