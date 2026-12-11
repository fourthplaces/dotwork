//! HTML / React Engine's own synthesis flywheel.
//!
//! Reads visual hierarchy & palette (optionally via `host.ai_vision_json`), authors explicit
//! zero-cascade `pc/card.pc` + `pc/theme.pc`, embeds dropped media cleanly, and reports its
//! own live progress steps directly through `SynthesisHost`.

use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine as _;

use crate::designer::VisionImageInput;
use crate::dotproj::{PcEntrypoint, ProjectSourceItem};
use crate::ingest::{StyleOption, SynthesizedOutput};

use super::{
    collect_visual_sources, init_theme_pc, EngineSynthesisFuture, EngineSynthesisResult,
    EngineSynthesizer, SynthesisHost, SynthesisProgress, SynthesisRequest,
};

pub struct HtmlSynthesizer;

impl EngineSynthesizer for HtmlSynthesizer {
    fn target_id(&self) -> &str {
        "html"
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
            target_id: "html".to_string(),
            label: "Paperclip HTML / UI".to_string(),
            description: Some("Zero-cascade Paperclip UI component and design token synthesis.".to_string()),
            kind: "builtin".to_string(),
            platforms: vec!["web".to_string()],
            intent_tags: vec![
                "ui".to_string(),
                "layout".to_string(),
                "html".to_string(),
                "css".to_string(),
                "card".to_string(),
                "dashboard".to_string(),
                "typography".to_string(),
                "form".to_string(),
            ],
            doodle_semantics: Some(
                "Freehand strokes indicate layout regions, wireframes, or elements to reshape/reposition; arrows indicate alignment, swap, or scroll/transition direction."
                    .to_string(),
            ),
            clarifiers: Vec::new(),
            supports_doodle_input: true,
            supports_motion_arrows: false,
            supports_layer_slicing: false,
            supports_private_drafts: true,
            styles,
            stages: vec![
                super::PipelineStageSpec {
                    id: "inspect-layout".to_string(),
                    label: "Inspecting Doodle & Components".to_string(),
                    description: Some("Read rough wireframe layout, tokens, and component hierarchy.".to_string()),
                    host_capability: None,
                    private: false,
                },
                super::PipelineStageSpec {
                    id: "apply-layout".to_string(),
                    label: "Applying Layout & Design Tokens".to_string(),
                    description: Some("Author structured Paperclip components and design tokens.".to_string()),
                    host_capability: Some("ai_json".to_string()),
                    private: false,
                },
                super::PipelineStageSpec {
                    id: "private-polish".to_string(),
                    label: "Verifying Visual Fit".to_string(),
                    description: Some("Critique spacing, alignment, and contrast in a private draft before publishing.".to_string()),
                    host_capability: Some("draft_staging".to_string()),
                    private: true,
                },
            ],
            prompt_guide: None,
        }
    }

    fn suggest_styles(&self, sources: &[ProjectSourceItem]) -> Vec<StyleOption> {
        let has_only_text = !sources.is_empty()
            && sources
                .iter()
                .all(|s| s.media_type.starts_with("text/") || s.media_type == "application/json");
        vec![StyleOption {
            id: "html-card".to_string(),
            label: "HTML / React Card".to_string(),
            target: "html".to_string(),
            badge: "HTML + React".to_string(),
            description:
                "Compile a responsive zero-cascade HTML/CSS & React component styled from your artwork and palette."
                    .to_string(),
            recommended: has_only_text,
            preview_kind: Some("card".to_string()),
        }]
    }

    fn owns_style(&self, style_id: &str) -> bool {
        style_id == "html-card"
    }

    fn synthesize<'a>(
        &'a self,
        req: &'a SynthesisRequest,
        host: &'a dyn SynthesisHost,
    ) -> EngineSynthesisFuture<'a> {
        Box::pin(async move {
            let steps = vec![
                "Reading visual hierarchy & palette".to_string(),
                "Generating theme.pc & card.pc".to_string(),
                "Preparing live HTML / React stage".to_string(),
            ];
            let emit = |step_index: usize, fraction: f32, detail: Option<String>| {
                host.report_progress(SynthesisProgress {
                    run_id: req.run_id.clone(),
                    target_id: "html".to_string(),
                    style_id: req.style_id.clone(),
                    style_label: "HTML / React Card".to_string(),
                    step_index,
                    total_steps: steps.len(),
                    steps: steps.clone(),
                    label: steps.get(step_index).cloned().unwrap_or_default(),
                    detail,
                    fraction,
                    preview_data_url: None,
                });
            };

            emit(0, 0.18, Some("Extracting color tokens & copy".to_string()));

            let visuals = collect_visual_sources(&req.sources, &req.sources_files);
            let mut eyebrow = "FEATURED STUDY".to_string();
            let mut heading = req.title.clone();
            let mut subtitle = req
                .art_direction
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(|d| format!("Directed study — {d}"))
                .unwrap_or_else(|| {
                    "Crafted from your dropped media with shared Paperclip tokens.".to_string()
                });
            let mut cta = "Explore".to_string();
            let dark_mood = req
                .art_direction
                .as_deref()
                .map(|d| {
                    let l = d.to_ascii_lowercase();
                    l.contains("dark") || l.contains("night") || l.contains("noir") || l.contains("midnight")
                })
                .unwrap_or(false);

            // Optional Vision LLM pass to infer real semantic copy & hierarchy from dropped art/mockup
            if host.ai_capabilities().ready {
                if let Some((src, bytes)) = visuals.first() {
                    let mime = if src.media_type.starts_with("image/") {
                        src.media_type.clone()
                    } else {
                        "image/png".to_string()
                    };
                    let direction = req
                        .art_direction
                        .as_deref()
                        .map(|d| format!("\nArtist direction: {d}"))
                        .unwrap_or_default();
                    let prompt = format!(
                        "Look at this image and suggest concise, tasteful UI card copy inspired by it.{direction}\n\
                         Return JSON: {{\"eyebrow\": \"...\", \"heading\": \"...\", \"subtitle\": \"...\", \"cta\": \"...\"}}"
                    );
                    if let Ok(v) = host
                        .ai_vision_json(
                            "You are a minimal editorial UI designer. Return strict JSON only.",
                            &prompt,
                            &[VisionImageInput {
                                mime_type: mime,
                                data_base64: B64.encode(bytes),
                            }],
                        )
                        .await
                    {
                        if let Some(s) = v.get("eyebrow").and_then(|x| x.as_str()) {
                            eyebrow = s.to_string();
                        }
                        if let Some(s) = v.get("heading").and_then(|x| x.as_str()) {
                            heading = s.to_string();
                        }
                        if let Some(s) = v.get("subtitle").and_then(|x| x.as_str()) {
                            subtitle = s.to_string();
                        }
                        if let Some(s) = v.get("cta").and_then(|x| x.as_str()) {
                            cta = s.to_string();
                        }
                    }
                }
            }

            emit(1, 0.62, Some("Authoring zero-cascade card.pc".to_string()));

            let (mut pc_files, mut pc_entries) = init_theme_pc(&req.title, &req.sources);
            let hero_img_block = visuals
                .first()
                .and_then(|(s, _)| s.embedded_path.as_deref())
                .map(|rel| {
                    let safe_rel = rel.replace('"', "'");
                    format!(
                        "    div mediaFrame {{\n\
      style {{\n\
        width: 100%\n\
        aspect-ratio: 16 / 10\n\
        border-radius: 10px\n\
        overflow: hidden\n\
        background: var(theme.deep)\n\
      }}\n\
      img artwork(src: \"source-files/{safe_rel}\", alt: \"{}\") {{\n\
        style {{\n\
          width: 100%\n\
          height: 100%\n\
          object-fit: cover\n\
          display: block\n\
        }}\n\
      }}\n\
    }}\n",
                        heading.replace('"', "'")
                    )
                })
                .unwrap_or_default();

            let surface_bg = if dark_mood { "#101218" } else { "var(theme.surface)" };
            let surface_ink = if dark_mood { "#f2f4f8" } else { "var(theme.ink)" };
            let card_pc = format!(
                "target html\n\n\
import \"./theme.pc\" as theme\n\n\
public style panelSurface {{\n\
  background: {surface_bg}\n\
  color: {surface_ink}\n\
  border: 1px solid var(theme.border)\n\
  border-radius: var(theme.radius)\n\
}}\n\n\
/** @frame(x: 40, y: 40, width: 480, height: 420) */\n\
public component InspirationCard {{\n\
  prop eyebrow = \"{}\"\n\
  prop title = \"{}\"\n\
  prop subtitle = \"{}\"\n\
  prop cta = \"{}\"\n\
  variant hovered trigger {{ \":hover\", \":focus-visible\" }}\n\
  render article root {{\n\
    style extends panelSurface {{\n\
      padding: 20px\n\
      display: flex\n\
      flex-direction: column\n\
      gap: 14px\n\
    }}\n\
    style variant hovered {{\n\
      border-color: var(theme.hot2)\n\
    }}\n\
{hero_img_block}\
    span tag {{\n\
      style {{\n\
        font-size: 11px\n\
        letter-spacing: 0.08em\n\
        color: var(theme.hot2)\n\
      }}\n\
      text eyebrow\n\
    }}\n\
    h2 heading {{\n\
      style {{ margin: 0; font-size: 22px; color: var(theme.ink) }}\n\
      text title\n\
    }}\n\
    p body {{\n\
      style {{ margin: 0; font-size: 13.5px; line-height: 1.5; color: var(theme.chrome) }}\n\
      text subtitle\n\
    }}\n\
    button action(type: \"button\") {{\n\
      style {{\n\
        align-self: flex-start\n\
        padding: 8px 16px\n\
        border-radius: 999px\n\
        border: none\n\
        background: var(theme.hot1)\n\
        color: var(theme.surface)\n\
        font-weight: 600\n\
      }}\n\
      text cta\n\
    }}\n\
    slot children\n\
  }}\n\
}}\n",
                eyebrow.replace('"', "'"),
                heading.replace('"', "'"),
                subtitle.replace('"', "'"),
                cta.replace('"', "'"),
            );

            pc_files.insert("card.pc".to_string(), card_pc);
            pc_entries.push(PcEntrypoint {
                id: "card".to_string(),
                path: "card.pc".to_string(),
                target: "html".to_string(),
                label: "HTML / React Card".to_string(),
                active: true,
            });

            emit(2, 1.0, Some("HTML / React stage ready".to_string()));

            Ok(EngineSynthesisResult {
                output: SynthesizedOutput {
                    style_id: req.style_id.clone(),
                    engine: "html".to_string(),
                    render_module_id: None,
                    pc_files,
                    pc_entries,
                    book_json: None,
                    preview_png: None,
                    summary: "Created an interactive card layout styled with the colors pulled from your media."
                        .to_string(),
                    quick_replies: vec![],
                    staged_variations: vec![],
                },
                derived_updates: vec![],
            })
        })
    }
}
