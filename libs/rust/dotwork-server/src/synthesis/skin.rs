//! WGSL Skin Engine's own synthesis flywheel.
//!
//! Extracts color mood & motion rhythm from dropped sources, binds `theme.pc` tokens into
//! `pc/skin.pc` for the Currents WGSL shader, and reports real progress through `SynthesisHost`.

use crate::dotproj::{PcEntrypoint, ProjectSourceItem};
use crate::ingest::{StyleOption, SynthesizedOutput};

use super::{
    init_theme_pc, EngineSynthesisFuture, EngineSynthesisResult, EngineSynthesizer, SynthesisHost,
    SynthesisProgress, SynthesisRequest,
};

pub struct SkinSynthesizer;

impl EngineSynthesizer for SkinSynthesizer {
    fn target_id(&self) -> &str {
        "dotwork/skin"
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
            target_id: "dotwork/skin".to_string(),
            label: "Portable GPU Shader / Skin".to_string(),
            description: Some("Cross-platform WGSL / Metal / GLSL shader synthesis and interactive sweet-spot tuning.".to_string()),
            kind: "builtin".to_string(),
            platforms: vec![
                "web".to_string(),
                "ios".to_string(),
                "android".to_string(),
                "macos".to_string(),
            ],
            intent_tags: vec![
                "shader".to_string(),
                "gpu".to_string(),
                "wgsl".to_string(),
                "metal".to_string(),
                "fluid".to_string(),
                "aurora".to_string(),
                "glow".to_string(),
                "ambient".to_string(),
                "portable-gpu".to_string(),
            ],
            doodle_semantics: Some(
                "Freehand strokes mark focal energy zones or glow regions; motion arrows set flow field vectors, turbulence direction, and animation tempo."
                    .to_string(),
            ),
            clarifiers: vec![super::PipelineClarifierSpec {
                id: "shader-feel".to_string(),
                when: Some("when visual mood or motion feel is unspecified".to_string()),
                question: "What visual energy fits best here?".to_string(),
                options: vec![
                    "Calm ambient aurora".to_string(),
                    "Tactile liquid currents".to_string(),
                    "Crisp reactive energy field".to_string(),
                ],
            }],
            supports_doodle_input: true,
            supports_motion_arrows: true,
            supports_layer_slicing: false,
            supports_private_drafts: true,
            styles,
            stages: vec![
                super::PipelineStageSpec {
                    id: "draft-shader".to_string(),
                    label: "Drafting Shader & Palette".to_string(),
                    description: Some("Map palette tokens and motion arrows onto GPU uniforms and flow fields.".to_string()),
                    host_capability: Some("ai_json".to_string()),
                    private: false,
                },
                super::PipelineStageSpec {
                    id: "compile-gpu".to_string(),
                    label: "Compiling Portable GPU Targets".to_string(),
                    description: Some("Validate WGSL -> MSL / GLSL / SPIR-V targets.".to_string()),
                    host_capability: None,
                    private: false,
                },
                super::PipelineStageSpec {
                    id: "private-polish".to_string(),
                    label: "Tuning Motion & Sweet Spots".to_string(),
                    description: Some("Critique frame timing and contrast privately before publishing.".to_string()),
                    host_capability: Some("draft_staging".to_string()),
                    private: true,
                },
            ],
            prompt_guide: None,
        }
    }

    fn suggest_styles(&self, sources: &[ProjectSourceItem]) -> Vec<StyleOption> {
        let has_audio = sources.iter().any(|s| s.media_type.starts_with("audio/"));
        let has_visual = sources.iter().any(|s| {
            s.media_type.starts_with("image/")
                || s.media_type.starts_with("video/")
                || s.media_type == "application/pdf"
        });
        vec![StyleOption {
            id: "skin-currents".to_string(),
            label: "Currents Shader Study".to_string(),
            target: "dotwork/skin".to_string(),
            badge: "WGSL · Metal · GLSL".to_string(),
            description:
                "Generate `pc/skin.pc` + `pc/theme.pc` binding your extracted palette onto a live cross-platform WGSL flow shader."
                    .to_string(),
            recommended: has_audio && !has_visual,
            preview_kind: Some("waves".to_string()),
        }]
    }

    fn owns_style(&self, style_id: &str) -> bool {
        style_id == "skin-currents"
    }

    fn synthesize<'a>(
        &'a self,
        req: &'a SynthesisRequest,
        host: &'a dyn SynthesisHost,
    ) -> EngineSynthesisFuture<'a> {
        Box::pin(async move {
            let steps = vec![
                "Extracting color mood & tokens".to_string(),
                "Binding WGSL Currents shader in skin.pc".to_string(),
                "Launching GPU Designer".to_string(),
            ];
            let emit = |step_index: usize, fraction: f32, detail: Option<String>| {
                host.report_progress(SynthesisProgress {
                    run_id: req.run_id.clone(),
                    target_id: "dotwork/skin".to_string(),
                    style_id: req.style_id.clone(),
                    style_label: "Currents Shader Study".to_string(),
                    step_index,
                    total_steps: steps.len(),
                    steps: steps.clone(),
                    label: steps.get(step_index).cloned().unwrap_or_default(),
                    detail,
                    fraction,
                    preview_data_url: None,
                });
            };

            emit(0, 0.22, Some("Deriving Oklab ink & stream palette".to_string()));
            let (mut pc_files, mut pc_entries) = init_theme_pc(&req.title, &req.sources);

            emit(1, 0.68, Some("Authoring pc/skin.pc".to_string()));
            let safe_id = req
                .title
                .to_ascii_lowercase()
                .chars()
                .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
                .collect::<String>()
                .trim_matches('-')
                .to_string();
            let id = if safe_id.is_empty() {
                "currents-study".to_string()
            } else {
                safe_id
            };
            let skin_pc = format!(
                "target dotwork/skin\n\n\
import \"./theme.pc\" as theme\n\n\
/**\n\
 * Currents WGSL flow study generated from project sources.\n\
 * @id(\"{id}\")\n\
 * @label(\"{}\")\n\
 */\n\
public component InspiredCurrents {{\n\
  namespace ink {{\n\
    prop lines = var(theme.ink)  {{ bind: \"ink\", label: \"Lines\", role: ink }}\n\
    prop deep  = var(theme.deep) {{ label: \"Line shade\" }}\n\
    prop far   = var(theme.far)  {{ label: \"Far tint\" }}\n\
    prop gap   = var(theme.gap)  {{ label: \"Gaps\", role: paper }}\n\
  }}\n\n\
  namespace stream {{\n\
    prop far  = var(theme.hot1) {{ bind: \"hot1\", label: \"Stream far\", role: accent }}\n\
    prop ball = var(theme.hot2) {{ bind: \"hot2\", label: \"Stream at ball\" }}\n\
    prop near = var(theme.hot3) {{ bind: \"hot3\", label: \"Stream near\" }}\n\
  }}\n\n\
  namespace flow {{\n\
    prop lines = 124  {{ label: \"Lines\", range: 20..260, step: 1 }}\n\
    prop wake  = 0.18 {{ label: \"Wake\", range: 0..0.3, step: 0.005 }}\n\
  }}\n\n\
  variant calm trigger {{ tap }}\n\n\
  render Skin(temporal: continuous, mixSpace: oklab) {{\n\
    style variant calm {{ flow.wake: 0.08 }}\n\
    Pass main(kind: wgsl, entry: \"shaders/currents.wgsl\", uses: [\"lt::hash\", \"lt::noise\"])\n\
  }}\n\
}}\n",
                req.title.replace('"', "'")
            );

            pc_files.insert("skin.pc".to_string(), skin_pc);
            pc_entries.push(PcEntrypoint {
                id: "skin".to_string(),
                path: "skin.pc".to_string(),
                target: "dotwork/skin".to_string(),
                label: "Currents Shader Study".to_string(),
                active: true,
            });

            emit(2, 1.0, Some("Currents GPU stage ready".to_string()));

            Ok(EngineSynthesisResult {
                output: SynthesizedOutput {
                    style_id: req.style_id.clone(),
                    engine: "render-module".to_string(),
                    render_module_id: Some("currents-wgsl".to_string()),
                    pc_files,
                    pc_entries,
                    book_json: None,
                    preview_png: None,
                    summary: "Styled the canvas as a flowing atmospheric background using the colors pulled from your media."
                        .to_string(),
                    quick_replies: vec![],
                    staged_variations: vec![],
                },
                derived_updates: vec![],
            })
        })
    }
}
