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

/// Live progress update emitted directly by whichever `EngineSynthesizer` is running,
/// broadcast over the session's SSE/WebSocket stream as `"synthesis_progress"`.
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
        }
    }

    fn ai_capabilities(&self) -> DesignerCapabilities {
        DesignerCapabilities {
            ready: false,
            provider: "none".to_string(),
            model: String::new(),
            has_gemini: false,
            has_anthropic: false,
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
