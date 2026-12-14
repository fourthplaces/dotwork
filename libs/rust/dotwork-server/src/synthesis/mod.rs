//! Engine-agnostic media-to-scene synthesis contract (`EngineSynthesizer`, `SynthesisHost`,
//! `SynthesisRegistry`) and live engine-owned `SynthesisProgress` events.
//!
//! Core crates (`dotwork-server`, `paperclip`, `paperclip-engine`) and Studio UI know NOTHING
//! about how any individual rendering engine turns dropped media into scenes. Each engine
//! brings its own flywheel (`EngineSynthesizer`), opts into only the generic `SynthesisHost`
//! capabilities it needs (`vision`, `ai_vision_json`, `report_progress`), and emits its own
//! live progress steps directly into the session's event bus.

pub mod brushwork;
pub mod html;
pub mod skin;

use std::collections::BTreeMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::designer::{DesignerCapabilities, VisionImageInput};
use crate::dotproj::{DerivedArtifact, PcEntrypoint, ProjectSourceItem};
use crate::ingest::{StyleOption, SynthesizedOutput};
use crate::vision::{VisionCapabilities, VisionOp, VisionResult};

/// Live progress update emitted directly by whichever `EngineSynthesizer` (or external
/// participant driving a custom engine's pipeline) is running, broadcast over the session's
/// SSE/WebSocket/Channel stream as `"synthesis_progress"`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SynthesisProgress {
    pub run_id: String,
    pub target_id: String,
    pub style_id: String,
    pub style_label: String,
    pub step_index: usize,
    pub total_steps: usize,
    pub steps: Vec<String>,
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    /// Normalized completion `0.0..=1.0`.
    pub fraction: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preview_data_url: Option<String>,
}

/// Declarative stage in any rendering engine's creative pipeline (built-in or custom `engines/<name>/schema.json`).
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PipelineStageSpec {
    pub id: String,
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// Optional generic host capability hint (`"vision"` | `"ai_image"` | `"ai_json"` | `"draft_staging"` | `"render_capture"`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub host_capability: Option<String>,
    /// True if this stage executes privately off-screen (e.g., self-critique polish loop) before atomic publish.
    #[serde(default)]
    pub private: bool,
}

/// Declarative style / recipe option advertised by any rendering engine's pipeline.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PipelineStyleSpec {
    pub id: String,
    pub label: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub recommended: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub badge: Option<String>,
}

/// Optional creative clarifier declared by an engine when a user's request is ambiguous.
/// Shown as a natural, jargon-free question with one-tap choices inside the comment thread.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PipelineClarifierSpec {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub when: Option<String>,
    pub question: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub options: Vec<String>,
}

fn default_pipeline_kind() -> String {
    "custom".to_string()
}

/// Engine-agnostic craft card & pipeline descriptor shared by BOTH compiled built-in synthesizers
/// (`kind: "builtin"`) and custom engines discovered purely from `engines/<name>/schema.json`
/// (`kind: "custom"`). Allows any connected participant (in-app, Claude, Codex, external SDK) to
/// match the right visual medium, interpret doodles, ask at most one natural creative clarifier,
/// and drive a custom engine's multi-stage pipeline with zero Rust or Studio changes.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct EnginePipelineSpec {
    pub target_id: String,
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// `"builtin"` if backed by a compiled `EngineSynthesizer`; `"custom"` if declared via `engines/<name>/schema.json`.
    #[serde(default = "default_pipeline_kind")]
    pub kind: String,
    /// Platforms this engine natively renders on (e.g. `["web"]`, `["web", "ios", "android", "macos"]`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub platforms: Vec<String>,
    /// Semantic intent tags for invisible medium matching (e.g. `["3d", "turntable", "pbr", "product"]`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub intent_tags: Vec<String>,
    /// Plain-English explanation of what freehand doodles and motion arrows mean in this engine.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub doodle_semantics: Option<String>,
    /// Optional 1-turn creative clarifiers to ask only when the user's request is genuinely open-ended.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub clarifiers: Vec<PipelineClarifierSpec>,
    #[serde(default)]
    pub supports_doodle_input: bool,
    #[serde(default)]
    pub supports_motion_arrows: bool,
    #[serde(default)]
    pub supports_layer_slicing: bool,
    #[serde(default)]
    pub supports_private_drafts: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub styles: Vec<PipelineStyleSpec>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub stages: Vec<PipelineStageSpec>,
    /// Optional author guidance for agents driving this engine's pipeline.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prompt_guide: Option<String>,
}

/// Parse an [`EnginePipelineSpec`] from a custom engine's `engines/<name>/schema.json`.
/// If the schema omits an explicit `"pipeline"` object, synthesizes a clean default custom-engine
/// pipeline descriptor automatically so every custom engine participates first-class.
pub fn parse_custom_engine_pipeline(schema_json: &str) -> Option<EnginePipelineSpec> {
    let val: Value = serde_json::from_str(schema_json).ok()?;
    let target_id = val
        .get("id")
        .or_else(|| val.get("target"))
        .and_then(Value::as_str)?
        .trim()
        .to_string();
    if target_id.is_empty() {
        return None;
    }
    let label = val
        .get("label")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(&target_id)
        .to_string();
    let description = val
        .get("description")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);

    let default_stages = || {
        vec![
            PipelineStageSpec {
                id: "read-intent".to_string(),
                label: "Reading Doodle & Canvas".to_string(),
                description: Some("Inspect active doodle strokes, motion arrows, references, and schema.".to_string()),
                host_capability: None,
                private: false,
            },
            PipelineStageSpec {
                id: "synthesize-scene".to_string(),
                label: format!("Building {label} Scene"),
                description: Some("Author `.pc` structure, assets, and behavior tailored to this engine's schema.".to_string()),
                host_capability: Some("ai_json".to_string()),
                private: false,
            },
            PipelineStageSpec {
                id: "private-polish".to_string(),
                label: "Private Self-Critique Polish".to_string(),
                description: Some("Stage multi-file drafts off-screen, critique, and tighten before publishing.".to_string()),
                host_capability: Some("draft_staging".to_string()),
                private: true,
            },
            PipelineStageSpec {
                id: "publish".to_string(),
                label: "Publishing to Live Canvas".to_string(),
                description: Some("Atomically commit polished scene & assets with 1-click Undo.".to_string()),
                host_capability: None,
                private: false,
            },
        ]
    };

    let parse_str_list = |node: Option<&Value>| -> Vec<String> {
        node.and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default()
    };

    let inferred_platforms = || -> Vec<String> {
        let rt = val
            .get("runtime")
            .or_else(|| val.get("runtimeKind"))
            .and_then(Value::as_str)
            .unwrap_or("web-dom");
        match rt {
            "portable-gpu" => vec![
                "web".to_string(),
                "ios".to_string(),
                "android".to_string(),
                "macos".to_string(),
            ],
            "platform-adapter" => {
                let mut inferred = Vec::new();
                if let Some(pb) = val.get("platformBindings").and_then(Value::as_object) {
                    if pb.contains_key("web") {
                        inferred.push("web".to_string());
                    }
                    if pb.contains_key("swiftui") {
                        inferred.push("ios".to_string());
                        inferred.push("macos".to_string());
                    }
                    if pb.contains_key("compose") {
                        inferred.push("android".to_string());
                    }
                }
                if inferred.is_empty() {
                    vec!["web".to_string()]
                } else {
                    inferred
                }
            }
            "native-ui" => vec!["ios".to_string(), "android".to_string()],
            _ => vec!["web".to_string()],
        }
    };

    if let Some(p) = val.get("pipeline").filter(|v| v.is_object()) {
        let styles: Vec<PipelineStyleSpec> = p
            .get("styles")
            .and_then(|v| serde_json::from_value(v.clone()).ok())
            .unwrap_or_default();
        let mut stages: Vec<PipelineStageSpec> = p
            .get("stages")
            .and_then(|v| serde_json::from_value(v.clone()).ok())
            .unwrap_or_default();
        if stages.is_empty() {
            stages = default_stages();
        }
        let mut platforms = parse_str_list(p.get("platforms").or_else(|| val.get("platforms")));
        if platforms.is_empty() {
            platforms = inferred_platforms();
        }
        let intent_tags = parse_str_list(p.get("intentTags").or_else(|| val.get("intentTags")));
        let doodle_semantics = p
            .get("doodleSemantics")
            .or_else(|| val.get("doodleSemantics"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        let clarifiers: Vec<PipelineClarifierSpec> = p
            .get("clarifiers")
            .or_else(|| val.get("clarifiers"))
            .and_then(|v| serde_json::from_value(v.clone()).ok())
            .unwrap_or_default();
        return Some(EnginePipelineSpec {
            target_id,
            label: p
                .get("label")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .unwrap_or(label),
            description: p
                .get("description")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .or(description),
            kind: "custom".to_string(),
            platforms,
            intent_tags,
            doodle_semantics,
            clarifiers,
            supports_doodle_input: p
                .get("supportsDoodleInput")
                .and_then(Value::as_bool)
                .unwrap_or(true),
            supports_motion_arrows: p
                .get("supportsMotionArrows")
                .and_then(Value::as_bool)
                .unwrap_or(true),
            supports_layer_slicing: p
                .get("supportsLayerSlicing")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            supports_private_drafts: p
                .get("supportsPrivateDrafts")
                .and_then(Value::as_bool)
                .unwrap_or(true),
            styles,
            stages,
            prompt_guide: p
                .get("promptGuide")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string),
        });
    }

    let mut platforms = parse_str_list(val.get("platforms"));
    if platforms.is_empty() {
        platforms = inferred_platforms();
    }
    let intent_tags = parse_str_list(val.get("intentTags"));
    let doodle_semantics = val
        .get("doodleSemantics")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    let clarifiers: Vec<PipelineClarifierSpec> = val
        .get("clarifiers")
        .and_then(|v| serde_json::from_value(v.clone()).ok())
        .unwrap_or_default();

    Some(EnginePipelineSpec {
        target_id: target_id.clone(),
        label: label.clone(),
        description,
        kind: "custom".to_string(),
        platforms,
        intent_tags,
        doodle_semantics,
        clarifiers,
        supports_doodle_input: true,
        supports_motion_arrows: true,
        supports_layer_slicing: false,
        supports_private_drafts: true,
        styles: vec![PipelineStyleSpec {
            id: format!("custom:{}", target_id.replace('/', "-")),
            label: format!("{label} Scene"),
            description: format!("Generate and polish a scene for custom engine `{target_id}`."),
            recommended: false,
            badge: Some("Custom Engine".to_string()),
        }],
        stages: default_stages(),
        prompt_guide: None,
    })
}

/// Optional derived artifact produced by an engine's flywheel (e.g. CoreML cutout, depth map,
/// segmented layer PNG, `.ply` point cloud) to persist back onto a project source.
#[derive(Debug, Clone)]
pub struct DerivedFileUpdate {
    pub source_id: String,
    pub artifact: DerivedArtifact,
    pub bytes: Vec<u8>,
    /// Optional refined foreground palette to replace the raw unmasked palette on the source.
    pub refined_palette: Option<Vec<String>>,
}

/// Engine-agnostic input handed to an `EngineSynthesizer`.
#[derive(Debug, Clone)]
pub struct SynthesisRequest {
    pub run_id: String,
    pub style_id: String,
    pub title: String,
    pub art_direction: Option<String>,
    pub sources: Vec<ProjectSourceItem>,
    pub sources_files: BTreeMap<String, Vec<u8>>,
}

/// Result returned by an `EngineSynthesizer`.
#[derive(Debug, Clone)]
pub struct EngineSynthesisResult {
    pub output: SynthesizedOutput,
    pub derived_updates: Vec<DerivedFileUpdate>,
}

pub type HostVisionFuture<'a> = Pin<Box<dyn Future<Output = Result<VisionResult, String>> + Send + 'a>>;
pub type HostAiJsonFuture<'a> = Pin<Box<dyn Future<Output = Result<Value, String>> + Send + 'a>>;
pub type HostAiImageFuture<'a> = Pin<Box<dyn Future<Output = Result<Vec<u8>, String>> + Send + 'a>>;
pub type EngineSynthesisFuture<'a> =
    Pin<Box<dyn Future<Output = Result<EngineSynthesisResult, String>> + Send + 'a>>;

/// Engine-agnostic capability host provided by `dotwork-server` to every `EngineSynthesizer`.
pub trait SynthesisHost: Send + Sync {
    fn vision_capabilities(&self) -> VisionCapabilities;
    fn ai_capabilities(&self) -> DesignerCapabilities;

    fn vision<'a>(&'a self, op: VisionOp, image_bytes: &'a [u8]) -> HostVisionFuture<'a>;

    fn ai_vision_json<'a>(
        &'a self,
        system_prompt: &'a str,
        user_prompt: &'a str,
        images: &'a [VisionImageInput],
    ) -> HostAiJsonFuture<'a>;

    /// Generate a full-color painted illustration conditioned on a rough sketch or reference image.
    fn ai_generate_image<'a>(
        &'a self,
        _prompt: &'a str,
        _reference_images: &'a [VisionImageInput],
    ) -> HostAiImageFuture<'a> {
        Box::pin(async { Err("Image generation unavailable on this SynthesisHost.".to_string()) })
    }

    fn report_progress(&self, progress: SynthesisProgress);
}

/// Trait implemented by every rendering engine that wants to participate in Magic Drop.
/// Each engine owns its own style catalog, its own synthesis flywheel, and its own progress steps.
pub trait EngineSynthesizer: Send + Sync {
    fn target_id(&self) -> &str;
    fn suggest_styles(&self, sources: &[ProjectSourceItem]) -> Vec<StyleOption>;
    fn owns_style(&self, style_id: &str) -> bool;
    fn describe_pipeline(&self, sources: &[ProjectSourceItem]) -> EnginePipelineSpec {
        let styles = self
            .suggest_styles(sources)
            .into_iter()
            .map(|o| PipelineStyleSpec {
                id: o.id,
                label: o.label,
                description: o.description,
                recommended: o.recommended,
                badge: if o.badge.is_empty() { None } else { Some(o.badge) },
            })
            .collect();
        EnginePipelineSpec {
            target_id: self.target_id().to_string(),
            label: self.target_id().to_string(),
            description: None,
            kind: "builtin".to_string(),
            platforms: vec!["web".to_string()],
            intent_tags: Vec::new(),
            doodle_semantics: None,
            clarifiers: Vec::new(),
            supports_doodle_input: true,
            supports_motion_arrows: true,
            supports_layer_slicing: false,
            supports_private_drafts: true,
            styles,
            stages: Vec::new(),
            prompt_guide: None,
        }
    }
    fn synthesize<'a>(
        &'a self,
        req: &'a SynthesisRequest,
        host: &'a dyn SynthesisHost,
    ) -> EngineSynthesisFuture<'a>;
}

/// Pluggable registry of engine-owned synthesizers.
pub struct SynthesisRegistry {
    engines: Vec<Arc<dyn EngineSynthesizer>>,
}

impl Default for SynthesisRegistry {
    fn default() -> Self {
        Self::with_builtins()
    }
}

impl SynthesisRegistry {
    pub fn empty() -> Self {
        Self { engines: Vec::new() }
    }

    pub fn with_builtins() -> Self {
        let mut reg = Self::empty();
        reg.register(Arc::new(brushwork::BrushworkSynthesizer));
        reg.register(Arc::new(skin::SkinSynthesizer));
        reg.register(Arc::new(html::HtmlSynthesizer));
        reg
    }

    pub fn register(&mut self, engine: Arc<dyn EngineSynthesizer>) {
        self.engines.push(engine);
    }

    pub fn suggest_styles(&self, sources: &[ProjectSourceItem]) -> Vec<StyleOption> {
        let mut all = Vec::new();
        for engine in &self.engines {
            all.extend(engine.suggest_styles(sources));
        }
        // Ensure exactly one top recommended option if any engine recommended one
        let mut saw_rec = false;
        for opt in &mut all {
            if opt.recommended {
                if saw_rec {
                    opt.recommended = false;
                } else {
                    saw_rec = true;
                }
            }
        }
        if !saw_rec {
            if let Some(first) = all.first_mut() {
                first.recommended = true;
            }
        }
        all
    }

    pub fn owns_style(&self, style_id: &str) -> bool {
        self.engines.iter().any(|e| e.owns_style(style_id))
    }

    pub fn describe_pipelines(&self, sources: &[ProjectSourceItem]) -> Vec<EnginePipelineSpec> {
        self.engines
            .iter()
            .map(|e| e.describe_pipeline(sources))
            .collect()
    }

    pub async fn synthesize(
        &self,
        req: &SynthesisRequest,
        host: &dyn SynthesisHost,
    ) -> Result<EngineSynthesisResult, String> {
        let Some(engine) = self.engines.iter().find(|e| e.owns_style(&req.style_id)) else {
            return Err(format!(
                "No registered rendering engine owns synthesis style \"{}\".",
                req.style_id
            ));
        };
        engine.synthesize(req, host).await
    }
}

/// Shared helper to construct the pure `theme.pc` entry + map cleanly.
pub fn init_theme_pc(title: &str, sources: &[ProjectSourceItem]) -> (BTreeMap<String, String>, Vec<PcEntrypoint>) {
    let mut pc_files = BTreeMap::new();
    pc_files.insert(
        "theme.pc".to_string(),
        crate::ingest::build_theme_pc(title, sources),
    );
    let pc_entries = vec![PcEntrypoint {
        id: "theme".to_string(),
        path: "theme.pc".to_string(),
        target: "any".to_string(),
        label: "Theme Tokens".to_string(),
        active: false,
    }];
    (pc_files, pc_entries)
}

/// Collect primary visual source items + raw image bytes (images, rasterized PDF pages, or video contact sheets).
pub fn collect_visual_sources<'a>(
    sources: &'a [ProjectSourceItem],
    sources_files: &'a BTreeMap<String, Vec<u8>>,
) -> Vec<(&'a ProjectSourceItem, &'a [u8])> {
    sources
        .iter()
        .filter_map(|s| {
            if s.media_type.starts_with("image/") && s.media_type != "image/svg+xml" {
                let path = s.embedded_path.as_deref()?;
                let bytes = sources_files.get(path)?.as_slice();
                Some((s, bytes))
            } else if let Some(derived) = s
                .derived
                .iter()
                .find(|d| d.kind == "pdf-page" || d.kind == "contact-sheet")
            {
                let bytes = sources_files.get(&derived.path)?.as_slice();
                Some((s, bytes))
            } else {
                None
            }
        })
        .collect()
}

/// No-op `SynthesisHost` useful for synchronous/offline tests or callers without SSE/Vision.
pub struct NullSynthesisHost;

impl SynthesisHost for NullSynthesisHost {
    fn vision_capabilities(&self) -> VisionCapabilities {
        VisionCapabilities {
            ready: false,
            provider: "none".to_string(),
            coreml_available: false,
            qwen_available: false,
            ops: vec![],
            provider_pinned: false,
        }
    }

    fn ai_capabilities(&self) -> DesignerCapabilities {
        DesignerCapabilities {
            ready: false,
            provider: "none".to_string(),
            model: String::new(),
            has_gemini: false,
            has_anthropic: false,
            ..Default::default()
        }
    }

    fn vision<'a>(&'a self, _op: VisionOp, _image_bytes: &'a [u8]) -> HostVisionFuture<'a> {
        Box::pin(async { Err("Vision disabled in NullSynthesisHost".to_string()) })
    }

    fn ai_vision_json<'a>(
        &'a self,
        _system_prompt: &'a str,
        _user_prompt: &'a str,
        _images: &'a [VisionImageInput],
    ) -> HostAiJsonFuture<'a> {
        Box::pin(async { Err("AI disabled in NullSynthesisHost".to_string()) })
    }

    fn report_progress(&self, _progress: SynthesisProgress) {}
}
