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
use serde_json::{json, Map, Value};

use crate::designer::VisionImageInput;
use crate::dotproj::{DerivedArtifact, PcEntrypoint, ProjectSourceItem};
use crate::ingest::{
    encode_framed_thumbnail, encode_framed_thumbnail_on_bg, extract_foreground_palette_from_bytes,
    extract_palette_from_image, image_to_brushwork_layers_with_cutout, merged_project_palette,
    StyleOption, SynthesizedOutput,
};
use crate::vision::VisionOp;

mod sketch;
mod skyline;
#[cfg(test)]
mod tests;

pub use sketch::detect_rough_sketch;
use sketch::*;
use skyline::*;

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

