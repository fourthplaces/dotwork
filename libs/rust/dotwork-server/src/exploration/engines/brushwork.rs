//! Brushwork Living Illustration [`CreativeEngine`] (`dotwork/brushwork`).
//!
//! Completely encapsulated behind the universal 2-verb seam (`describe` + `explore`):
//! - Zero dependency on `SessionStore`, Studio chat chrome, or vendor provider names.
//! - Root exploration (`Generate`): interprets seed doodle once → fans out `N` independent
//!   illustrated studies (bounded concurrency, per-slot isolation) → builds fast living
//!   Brushwork GPU previews packaged via canonical `dotwork_compiler::export::bundle_for_book`
//!   (containing compiled Metal MSL + WebGPU/WebGL2 passes for native iOS & Web playback!).
//! - Lazy enhancement (`Continue`, `fidelity: Full`): invokes semantic `host.run_vision`
//!   (`Decompose` / `Cutout`), consumes multi-layer outputs when available (degrading cleanly
//!   when offline or on Linux without CoreML), rigs staggered parallax depth + wind motion, and
//!   emits an immutable higher revision (`r2`/`r3`) without rug-pulling the inspected preview.
//! - Stage-aware locking (`lock_checkpoint`):
//!   - `Keep illustration`: verifiably reuses the exact upstream illustration digest and varies
//!     downstream brushwork craft (`N` distinct filter/density/parallax/wind interpretations).
//!   - `Keep illustration & depth`: verifiably reuses the exact sliced layer manifest and varies
//!     living motion & brushwork treatment.

use std::collections::BTreeMap;
use std::io::Cursor;
use std::sync::Arc;

use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine as _;
use dotwork_compiler::export::{bundle_for_book, BuildOptions, Container};
use dotwork_runtime::schema::book::BookDocument;
use dotwork_runtime::schema::Platform;
use image::{DynamicImage, ImageFormat, Rgba, RgbaImage};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use tokio::sync::Semaphore;

use crate::designer::VisionImageInput;
use crate::exploration::protocol::{
    ArtifactRole, Candidate, CandidateDocPatch, CandidateReadiness, CheckpointOffer,
    ControlEffect, ControlOption, CountBounds, CreativeEngine, CreativeExploreFuture,
    DescribeContext, EngineAvailability, EngineControlKind, EngineControlSpec, EngineEvent,
    EngineOffer, ExploreIntent, ExploreRequest, HostCapabilities, InputKind, InteractionMode,
    ReflectionDiff, SteeringCapabilities,
};
use crate::ingest::{
    extract_palette_from_image, image_to_brushwork_layers, image_to_brushwork_layers_with_cutout,
    image_to_brushwork_painting,
};
use crate::vision::VisionOp;

const OUTPUT_PROFILE_BRUSHWORK_GPU: &str = "dotwork.brushwork.gpu.v1";
const OUTPUT_PROFILE_STUDY_IMAGE: &str = "image.study.v1";
const OUTPUT_PROFILE_POSTER: &str = "image.poster.v1";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct BrushworkLayerRef {
    id: String,
    label: String,
    digest: String,
    depth_z: f32,
    sway: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct BrushworkCheckpointPayload {
    kind: String, // "illustration" | "sliced"
    interpretation: String,
    illustration_digest: String,
    medium: String,
    #[serde(default)]
    look_preset: Option<String>,
    palette: Vec<String>,
    #[serde(default)]
    layers: Vec<BrushworkLayerRef>,
}

/// Paired illustration direction + calibrated `@dotwork/particle-shapes` `book.look` filter preset.
#[derive(Debug, Clone)]
struct CraftRecipe {
    name: &'static str,
    medium: &'static str,
    /// Exact key from `@dotwork/particle-shapes` `STYLES` (`libs/particle-host/src/style.ts`).
    look_preset: &'static str,
    bg_hex: &'static str,
    dot_budget: usize,
    dot_scale: f32,
    wind_speed: f32,
    depth_scale: f32,
    tint_rgb: [f32; 3],
    prompt_clause: &'static str,
}

const CRAFT_RECIPES: &[CraftRecipe] = &[
    CraftRecipe {
        name: "Luminous Watercolor",
        medium: "watercolor",
        look_preset: "gouache studio",
        bg_hex: "#f7f4ec",
        dot_budget: 10500,
        dot_scale: 1.05,
        wind_speed: 0.85,
        depth_scale: 1.05,
        tint_rgb: [0.96, 0.99, 1.04],
        prompt_clause: "delicate misty Japanese watercolor and gouache washes on cold-press cotton paper, airy twilight atmosphere, luminous pigment blooms, Studio Ghibli background painting sensibility",
    },
    CraftRecipe {
        name: "Studio Ghibli Gouache",
        medium: "gouache",
        look_preset: "gouache studio",
        bg_hex: "#f2ece0",
        dot_budget: 11200,
        dot_scale: 1.02,
        wind_speed: 1.0,
        depth_scale: 1.25,
        tint_rgb: [1.06, 0.98, 0.88],
        prompt_clause: "rich matte Studio Ghibli storybook gouache brushwork, warm golden sky light, expressive hand-painted clouds and foliage, cinematic painterly depth",
    },
    CraftRecipe {
        name: "Shin-Hanga Woodblock",
        medium: "woodblock",
        look_preset: "gouache studio",
        bg_hex: "#f3ead8",
        dot_budget: 11500,
        dot_scale: 0.98,
        wind_speed: 0.75,
        depth_scale: 1.4,
        tint_rgb: [0.82, 0.86, 1.12],
        prompt_clause: "crisp Japanese shin-hanga ukiyo-e woodblock print, indigo dusk sky, luminous warm coral and gold highlights, clean layered silhouettes on mulberry paper",
    },
    CraftRecipe {
        name: "Rich Impasto Oil",
        medium: "impasto",
        look_preset: "oil painting",
        bg_hex: "#ece6da",
        dot_budget: 11800,
        dot_scale: 1.05,
        wind_speed: 1.15,
        depth_scale: 1.30,
        tint_rgb: [1.05, 1.01, 0.93],
        prompt_clause: "vibrant post-impressionist impasto oil painting with thick palette-knife brushwork, golden-hour light, textured directional strokes and rich atmospheric depth",
    },
    CraftRecipe {
        name: "Sumi-e Ink & Paper",
        medium: "ink-wash",
        look_preset: "sumi-e",
        bg_hex: "#f2ece0",
        dot_budget: 9600,
        dot_scale: 1.0,
        wind_speed: 0.5,
        depth_scale: 0.85,
        tint_rgb: [0.95, 0.95, 0.92],
        prompt_clause: "minimalist sumi-e ink calligraphy with restrained mineral-pigment wash on textured washi paper, meditative negative space",
    },
    CraftRecipe {
        name: "Sunlit Pastel Drift",
        medium: "pastel",
        look_preset: "fine gouache",
        bg_hex: "#faf2ea",
        dot_budget: 10200,
        dot_scale: 1.08,
        wind_speed: 1.35,
        depth_scale: 1.15,
        tint_rgb: [1.08, 1.02, 0.94],
        prompt_clause: "luminous dry pastel chalk strokes on warm cream tooth paper, breezy sunlit highlights and soft feathered edges",
    },
    CraftRecipe {
        name: "Pointillist Golden Hour",
        medium: "pointillist",
        look_preset: "pointillist",
        bg_hex: "#efece4",
        dot_budget: 11200,
        dot_scale: 0.96,
        wind_speed: 1.4,
        depth_scale: 1.35,
        tint_rgb: [1.02, 1.03, 0.97],
        prompt_clause: "vibrant post-impressionist pointillist dabbing, shimmering broken color, lively directional wind rhythm",
    },
];

pub struct BrushworkCreativeEngine;

impl BrushworkCreativeEngine {
    pub fn new() -> Self {
        Self
    }

    fn default_controls() -> Vec<EngineControlSpec> {
        vec![
            EngineControlSpec {
                id: "medium".to_string(),
                label: "Illustration Style".to_string(),
                kind: EngineControlKind::Pills,
                effect: ControlEffect::Reroll,
                live_binding: None,
                default_value: json!("auto"),
                min: None,
                max: None,
                step: None,
                options: vec![
                    ControlOption { value: "auto".into(), label: "Auto Mix".into() },
                    ControlOption { value: "watercolor".into(), label: "Watercolor".into() },
                    ControlOption { value: "gouache".into(), label: "Ghibli Gouache".into() },
                    ControlOption { value: "woodblock".into(), label: "Woodblock".into() },
                    ControlOption { value: "impasto".into(), label: "Impasto Oil".into() },
                    ControlOption { value: "ink-wash".into(), label: "Sumi-e Ink".into() },
                    ControlOption { value: "pastel".into(), label: "Pastel".into() },
                ],
                group: Some("Illustration".to_string()),
            },
            EngineControlSpec {
                id: "lookPreset".to_string(),
                label: "Brushwork Filter".to_string(),
                kind: EngineControlKind::Select,
                effect: ControlEffect::Live,
                live_binding: Some("look".to_string()),
                default_value: json!("auto"),
                min: None,
                max: None,
                step: None,
                options: vec![
                    ControlOption { value: "auto".into(), label: "Matched to Style".into() },
                    ControlOption { value: "gouache studio".into(), label: "Gouache Studio (Painterly)".into() },
                    ControlOption { value: "watercolour".into(), label: "Watercolour".into() },
                    ControlOption { value: "fine gouache".into(), label: "Fine Gouache".into() },
                    ControlOption { value: "impasto".into(), label: "Impasto".into() },
                    ControlOption { value: "oil on linen".into(), label: "Oil on Linen".into() },
                    ControlOption { value: "oil painting".into(), label: "Oil Painting (Painterly)".into() },
                    ControlOption { value: "oil framed".into(), label: "Oil Framed".into() },
                    ControlOption { value: "gallery oil".into(), label: "Gallery Oil".into() },
                    ControlOption { value: "sumi-e".into(), label: "Sumi-e".into() },
                    ControlOption { value: "ink".into(), label: "Ink".into() },
                    ControlOption { value: "chalk".into(), label: "Chalk".into() },
                    ControlOption { value: "pointillist".into(), label: "Pointillist".into() },
                    ControlOption { value: "moonlight".into(), label: "Moonlight".into() },
                ],
                group: Some("Brushwork Filter".to_string()),
            },
            EngineControlSpec {
                id: "paperTooth".to_string(),
                label: "Paper tooth".to_string(),
                kind: EngineControlKind::Slider,
                effect: ControlEffect::Live,
                live_binding: Some("paper".to_string()),
                default_value: json!(0.28),
                min: Some(0.0),
                max: Some(0.6),
                step: Some(0.02),
                options: vec![],
                group: Some("Brushwork Filter".to_string()),
            },
            EngineControlSpec {
                id: "bristleGrain".to_string(),
                label: "Bristles".to_string(),
                kind: EngineControlKind::Slider,
                effect: ControlEffect::Live,
                live_binding: Some("bristles".to_string()),
                default_value: json!(6.0),
                min: Some(1.0),
                max: Some(14.0),
                step: Some(1.0),
                options: vec![],
                group: Some("Brushwork Filter".to_string()),
            },
            EngineControlSpec {
                id: "strokeDensity".to_string(),
                label: "Stroke density".to_string(),
                kind: EngineControlKind::Slider,
                effect: ControlEffect::Live,
                live_binding: Some("density".to_string()),
                default_value: json!(1.0),
                min: Some(0.3),
                max: Some(1.6),
                step: Some(0.05),
                options: vec![],
                group: Some("Brushwork".to_string()),
            },
            EngineControlSpec {
                id: "depthParallax".to_string(),
                label: "Depth parallax".to_string(),
                kind: EngineControlKind::Slider,
                effect: ControlEffect::Live,
                live_binding: Some("depth".to_string()),
                default_value: json!(1.0),
                min: Some(0.0),
                max: Some(2.0),
                step: Some(0.05),
                options: vec![],
                group: Some("Brushwork".to_string()),
            },
            EngineControlSpec {
                id: "windSpeed".to_string(),
                label: "Wind speed".to_string(),
                kind: EngineControlKind::Slider,
                effect: ControlEffect::Live,
                live_binding: Some("wind".to_string()),
                default_value: json!(1.0),
                min: Some(0.0),
                max: Some(2.5),
                step: Some(0.05),
                options: vec![],
                group: Some("Motion".to_string()),
            },
        ]
    }
}

fn map_clarifier_to_medium(answer: &str) -> Option<&'static str> {
    let lower = answer.trim().to_ascii_lowercase();
    if lower.contains("watercolor") || lower.contains("watercolour") {
        Some("watercolor")
    } else if lower.contains("ghibli") || lower.contains("gouache") {
        Some("gouache")
    } else if lower.contains("woodblock") || lower.contains("ukiyo") || lower.contains("shin-hanga") {
        Some("woodblock")
    } else if lower.contains("impasto") || lower.contains("oil") {
        Some("impasto")
    } else if lower.contains("sumi") || lower.contains("ink") {
        Some("ink-wash")
    } else if lower.contains("pastel") || lower.contains("chalk") {
        Some("pastel")
    } else if lower.contains("pointill") {
        Some("pointillist")
    } else {
        None
    }
}

fn build_book_look_json(
    recipe: &CraftRecipe,
    look_preset_override: Option<&str>,
    paper_override: Option<f32>,
    bristles_override: Option<f32>,
) -> Value {
    let preset = look_preset_override
        .map(str::trim)
        .filter(|s| !s.is_empty() && *s != "auto")
        .unwrap_or(recipe.look_preset);
    // Preserve the full shader calibration of `@dotwork/particle-shapes` STYLES presets
    // (Kubelka-Munk pigment mixing, Sobel impasto relief, curved bristles, cold-press paper)
    // and only override `paper` / `bristles` when explicitly steered by live controls!
    let mut obj = Map::new();
    obj.insert("preset".to_string(), Value::String(preset.to_string()));
    obj.insert("bg".to_string(), Value::String(recipe.bg_hex.to_string()));
    if let Some(p) = paper_override {
        obj.insert("paper".to_string(), json!(p.clamp(0.0, 0.8)));
    }
    if let Some(b) = bristles_override {
        obj.insert("bristles".to_string(), json!(b.clamp(1.0, 16.0)));
    }
    Value::Object(obj)
}

fn sanitize_pc_ident(raw: &str) -> String {
    let mut out = String::new();
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch);
        } else if ch == '-' || ch == '_' || ch == ' ' {
            out.push('_');
        }
    }
    if out.is_empty() || out.chars().next().is_some_and(|c| c.is_ascii_digit()) {
        out.insert(0, 'l');
    }
    out
}

fn to_pascal_case(raw: &str) -> String {
    let mut out = String::new();
    for part in raw.split(|c: char| !c.is_ascii_alphanumeric()) {
        let mut chars = part.chars();
        if let Some(first) = chars.next() {
            out.push(first.to_ascii_uppercase());
            out.extend(chars.map(|c| c.to_ascii_lowercase()));
        }
    }
    if out.is_empty() || out.chars().next().is_some_and(|c| c.is_ascii_digit()) {
        out.insert_str(0, "Layer");
    }
    out
}

impl Default for BrushworkCreativeEngine {
    fn default() -> Self {
        Self::new()
    }
}

fn stable_hash(s: &str) -> usize {
    let mut h: u64 = 14695981039346656037;
    for b in s.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(1099511628211);
    }
    h as usize
}

fn select_recipe(slot: usize, nonce: &str, medium_pref: Option<&str>, drift: f32) -> &'static CraftRecipe {
    if let Some(pref) = medium_pref.filter(|m| !m.is_empty() && *m != "auto") {
        if slot == 0 && drift < 0.65 {
            if let Some(exact) = CRAFT_RECIPES.iter().find(|r| r.medium == pref) {
                return exact;
            }
        }
    }
    let offset = stable_hash(nonce) % CRAFT_RECIPES.len();
    &CRAFT_RECIPES[(offset + slot) % CRAFT_RECIPES.len()]
}

fn encode_png(img: &RgbaImage) -> Result<Vec<u8>, String> {
    let mut buf = Vec::new();
    let dyn_img = DynamicImage::ImageRgba8(img.clone());
    dyn_img
        .write_to(&mut Cursor::new(&mut buf), ImageFormat::Png)
        .map_err(|e| format!("encode PNG: {e}"))?;
    Ok(buf)
}

/// Deterministic stylized study renderer used when image generation is unavailable/offline
/// (produces genuinely distinct visual treatments per slot + drift so offline & CI tests work end-to-end).
fn synthesize_local_study_png(
    seed_img: Option<&DynamicImage>,
    recipe: &CraftRecipe,
    slot: usize,
    nonce: &str,
) -> Result<Vec<u8>, String> {
    let (w, h) = (320u32, 240u32);
    let bg_rgb = parse_hex_rgb(recipe.bg_hex).unwrap_or([245, 241, 232]);
    let mut out = RgbaImage::from_pixel(w, h, Rgba([bg_rgb[0], bg_rgb[1], bg_rgb[2], 255]));
    let seed_h = stable_hash(&format!("{nonce}:{slot}")) as u32;

    if let Some(src) = seed_img {
        let resized = src.resize_exact(w, h, image::imageops::FilterType::Triangle).to_rgba8();
        for y in 0..h {
            let fy = y as f32 / h as f32;
            for x in 0..w {
                let px = resized.get_pixel(x, y);
                let fx = x as f32 / w as f32;
                let wash = ((fx * 3.1 + fy * 2.3 + (slot as f32) * 1.1).sin() * 14.0) as i32;
                let r = (((px[0] as f32 * recipe.tint_rgb[0]) as i32) + wash).clamp(0, 255) as u8;
                let g = (((px[1] as f32 * recipe.tint_rgb[1]) as i32) + wash / 2).clamp(0, 255) as u8;
                let b = (((px[2] as f32 * recipe.tint_rgb[2]) as i32) - wash / 2).clamp(0, 255) as u8;
                let a = px[3];
                if a > 24 {
                    let alpha = a as f32 / 255.0;
                    let mr = (bg_rgb[0] as f32 * (1.0 - alpha) + r as f32 * alpha) as u8;
                    let mg = (bg_rgb[1] as f32 * (1.0 - alpha) + g as f32 * alpha) as u8;
                    let mb = (bg_rgb[2] as f32 * (1.0 - alpha) + b as f32 * alpha) as u8;
                    out.put_pixel(x, y, Rgba([mr, mg, mb, 255]));
                }
            }
        }
    } else {
        // Expressive atmospheric landscape wash when started from text-only seed
        let horizon = (h as f32 * (0.56 + ((seed_h % 17) as f32 - 8.0) * 0.01)) as u32;
        for y in 0..h {
            let t = y as f32 / h as f32;
            for x in 0..w {
                let fx = x as f32 / w as f32;
                let wave = ((fx * 5.0 + slot as f32 * 1.3).sin() * 10.0) as i32;
                let is_ground = (y as i32) > (horizon as i32 + wave);
                let (br, bg, bb) = if is_ground {
                    (
                        ((52.0 + 48.0 * fx) * recipe.tint_rgb[0]).clamp(0.0, 255.0) as u8,
                        ((84.0 + 42.0 * (1.0 - t)) * recipe.tint_rgb[1]).clamp(0.0, 255.0) as u8,
                        ((74.0 + 36.0 * t) * recipe.tint_rgb[2]).clamp(0.0, 255.0) as u8,
                    )
                } else {
                    (
                        ((bg_rgb[0] as f32 * (0.9 + 0.1 * (1.0 - t))) * recipe.tint_rgb[0])
                            .clamp(0.0, 255.0) as u8,
                        ((bg_rgb[1] as f32 * (0.88 + 0.12 * (1.0 - t))) * recipe.tint_rgb[1])
                            .clamp(0.0, 255.0) as u8,
                        ((bg_rgb[2] as f32 * (0.94 + 0.06 * fx)) * recipe.tint_rgb[2])
                            .clamp(0.0, 255.0) as u8,
                    )
                };
                out.put_pixel(x, y, Rgba([br, bg, bb, 255]));
            }
        }
    }
    encode_png(&out)
}

fn parse_hex_rgb(hex: &str) -> Option<[u8; 3]> {
    let h = hex.trim().trim_start_matches('#');
    if h.len() != 6 {
        return None;
    }
    let r = u8::from_str_radix(&h[0..2], 16).ok()?;
    let g = u8::from_str_radix(&h[2..4], 16).ok()?;
    let b = u8::from_str_radix(&h[4..6], 16).ok()?;
    Some([r, g, b])
}

/// Build an ambient atmospheric wind-mote / drifting-pollen particle painting so the air
/// across a multiplane landscape visibly shimmers and flows in the breeze.
fn build_ambient_breeze_painting(palette: &[String]) -> Value {
    let warm_palette: Vec<String> = if palette.len() >= 3 {
        vec![
            "#fff8e2".to_string(),
            palette[1].clone(),
            palette[2].clone(),
            "#f5e2a8".to_string(),
        ]
    } else {
        vec![
            "#fff8e2".to_string(),
            "#f5e2a8".to_string(),
            "#e8d29c".to_string(),
            "#ffffff".to_string(),
        ]
    };
    let count = 110usize;
    let mut xs = Vec::with_capacity(count);
    let mut ys = Vec::with_capacity(count);
    let mut cs = Vec::with_capacity(count);
    let mut angles = Vec::with_capacity(count);
    let mut widths = Vec::with_capacity(count);
    let mut lengths = Vec::with_capacity(count);
    let mut state: u32 = 0x51a7_3c91;
    let mut next_u32 = || -> u32 {
        state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        state
    };
    for i in 0..count {
        let rx = (next_u32() % 600) + 20;
        let ry = (next_u32() % 430) + 25;
        xs.push(rx);
        ys.push(ry);
        cs.push(i % warm_palette.len());
        angles.push(14 + (i % 16) as i32);
        widths.push(5 + (i % 4) as u32);
        lengths.push(7 + (i % 5) as u32);
    }
    json!({
        "picture": "ambient_breeze_paint",
        "width": 640,
        "height": 480,
        "painted": 0.25,
        "palette": warm_palette,
        "x": xs,
        "y": ys,
        "c": cs,
        "a": angles,
        "w": widths,
        "rl": lengths,
    })
}

/// Build a canonical [`BookDocument`] + `.pc` files + **compiled `dotwork.brushwork.gpu.v1` Metal/Web bundle**
/// using Dotwork's native **Hybrid Multiplane + 4-Pass Painterly** architecture:
/// - Sliced environmental planes (`0..N-2`) are emitted as first-class Paperclip `Backplate(...)`
///   elements rendered full-res into the GPU G-Buffer with staggered `depth`, cosine `parallax`,
///   and continuous sky `drift`.
/// - Living foreground subjects (`N-1`) are rigged as responsive painted `Entity` elements with
///   real GPU wind `Flow(kind: "curl" | "wave")`, `swing`, and synchronized `Effect(move, returns: true)`
///   parallax breathing — plus an `ambient_breeze` sunlit-mote stream.
/// - `layeredManifest` is emitted onto `book.json` so Studio's PipelineStrip exposes every sliced layer.
#[allow(clippy::too_many_arguments)]
fn build_brushwork_book_and_bundle(
    title: &str,
    recipe: &CraftRecipe,
    primary_png: &[u8],
    layers: &[(&str, &str, &[u8], f32, f32)],
    single_cutout_png: Option<&[u8]>,
    use_semantic_fallback: bool,
    wind_override: f32,
    density_override: f32,
    depth_override: f32,
    look_preset_override: Option<&str>,
    paper_override: Option<f32>,
    bristles_override: Option<f32>,
) -> Result<(BookDocument, Vec<u8>, Vec<u8>, BTreeMap<String, String>), String> {
    let dot_budget = ((recipe.dot_budget as f32) * density_override.clamp(0.3, 1.8)) as usize;
    let mut paintings_map = Map::new();
    let mut entities_map = Map::new();
    let mut living_holds = Map::new();
    let mut calm_holds = Map::new();
    let mut backplates_vec: Vec<Value> = Vec::new();
    let mut manifest_layers: Vec<Value> = Vec::new();
    let mut palette: Vec<String> = vec![recipe.bg_hex.to_string()];
    let mut pc_component_defs = String::new();
    let mut pc_backplate_lines = String::new();
    let mut pc_living_holds = String::new();
    let mut pc_calm_holds = String::new();

    let mut push_palette = |painted_val: &Value| {
        if let Some(arr) = painted_val.get("palette").and_then(Value::as_array) {
            for c in arr.iter().filter_map(Value::as_str) {
                if !palette.iter().any(|p| p == c) {
                    palette.push(c.to_string());
                }
            }
        }
    };

    let wind_scale = (recipe.wind_speed * wind_override).clamp(0.25, 2.5);
    let parallax_dur = (10.5 / wind_scale.max(0.45)).clamp(5.0, 18.0);
    let depth_mul = (recipe.depth_scale * depth_override).clamp(0.3, 2.2);

    if !layers.is_empty() {
        // Hybrid multiplane choreography for Qwen-Image-Layered (4-6 RGBA layers) or CoreML slices:
        // - Environmental / depth planes (0..N-2) -> native GPU `Backplate(...)` with staggered
        //   depth, cosine multiplane parallax, and subtle sky drift (rendered full-res into G-Buffer!)
        // - Closest living hero layer (N-1) -> high-density rigged `Entity` with visible curl/wave
        //   wind motion + synchronized parallax sway, plus full `Backplate` fallback for Plane mode.
        let n_layers = layers.len();
        for (idx, (layer_id, layer_label, layer_bytes, _depth_z, _sway)) in layers.iter().enumerate()
        {
            let clean_id = sanitize_pc_ident(layer_id);
            let paint_key = format!("{clean_id}_paint");
            let asset_rel = format!("assets/layers/{clean_id}.png");
            let is_sky = idx == 0;
            let is_hero = n_layers >= 2 && idx == n_layers - 1;
            let role = if is_sky {
                "sky"
            } else if is_hero {
                "subject"
            } else if idx == 1 && n_layers >= 4 {
                "far"
            } else if idx + 2 == n_layers && n_layers >= 4 {
                "foliage"
            } else {
                "mid"
            };
            let t = if n_layers <= 1 {
                0.5
            } else {
                idx as f32 / (n_layers - 1) as f32
            };
            // Back-to-front depth progression: 0.85 (sky) -> 0.52 (far) -> 0.25 (mid) -> -0.05 (hero)
            let bp_depth = (0.85 - t * 0.90).clamp(-0.12, 0.92);
            // Progressive multiplane parallax: distant layers move gently, closer planes glide more!
            let px = ((0.015 + t * 0.068) * depth_mul).clamp(0.008, 0.14);
            let py = ((0.003 + t * 0.011) * depth_mul).clamp(0.002, 0.028);
            let drift_x = if is_sky && n_layers >= 3 {
                (0.0024 * wind_scale).clamp(0.0, 0.008)
            } else {
                0.0
            };

            let layer_budget = if is_hero {
                (dot_budget * 52 / 100).max(3200)
            } else if is_sky {
                (dot_budget * 26 / 100).max(1600)
            } else {
                ((dot_budget * 22 / 100) / (n_layers.saturating_sub(2)).max(1)).max(1200)
            };
            let painted_opt = image_to_brushwork_painting(layer_bytes, &paint_key, layer_budget).ok();
            if let Some(ref painted_val) = painted_opt {
                push_palette(painted_val);
                paintings_map.insert(paint_key.clone(), painted_val.clone());
            }

            let safe_label = layer_label.replace('"', "'");
            if !is_hero {
                // Native Paperclip multiplane GPU Backplate!
                let bp_size = if is_sky { 1.18 } else { 1.12 };
                backplates_vec.push(json!({
                    "id": clean_id,
                    "label": safe_label,
                    "role": role,
                    "imageUrl": asset_rel,
                    "depth": bp_depth,
                    "size": bp_size,
                    "parallax": [px, py],
                    "parallaxDuration": parallax_dur,
                    "drift": [drift_x, 0.0],
                    "wrap": is_sky && drift_x > 0.0,
                    "opacity": 1.0,
                    "visible": true,
                }));
                let drift_clause = if drift_x > 0.0 {
                    format!(", drift: [{drift_x:.4}, 0], wrap: true")
                } else {
                    String::new()
                };
                pc_backplate_lines.push_str(&format!(
                    "    Backplate {clean_id}(id: \"{clean_id}\", label: \"{safe_label}\", role: \"{role}\", imageUrl: \"{asset_rel}\", depth: {bp_depth:.3}, size: {bp_size:.2}, parallax: [{px:.4}, {py:.4}], parallaxDuration: {parallax_dur:.2}{drift_clause})\n"
                ));
                manifest_layers.push(json!({
                    "id": clean_id,
                    "label": safe_label,
                    "role": role,
                    "depth": bp_depth,
                    "renderMode": "plane",
                    "url": asset_rel,
                }));

                // For foliage / midground tree canopy planes (when N >= 4), also add a subtle swaying
                // brushstroke accent overlay so leaves visibly rustle in the wind!
                if role == "foliage" && painted_opt.is_some() {
                    let foliage_id = format!("{clean_id}_rustle");
                    let rustle_dur = (4.2 / wind_scale).clamp(2.2, 8.0);
                    let rustle_far = (0.022 * wind_scale).clamp(0.010, 0.048);
                    let comp_name = to_pascal_case(&foliage_id);
                    entities_map.insert(
                        foliage_id.clone(),
                        json!({
                            "id": foliage_id,
                            "label": format!("{safe_label} Wind Rustle"),
                            "brush": (0.64 * recipe.dot_scale).clamp(0.36, 1.05),
                            "forms": {
                                "main": {
                                    "painting": paint_key,
                                    "flows": [
                                        { "kind": "curl", "duration": rustle_dur, "far": rustle_far, "grain": 2.2, "gust": 0.65 },
                                        { "kind": "wave", "duration": rustle_dur * 1.25, "far": rustle_far * 0.65, "waves": 1.6 }
                                    ]
                                },
                                "still": { "painting": paint_key }
                            }
                        }),
                    );
                    living_holds.insert(
                        foliage_id.clone(),
                        json!({
                            "as": "main",
                            "at": [0.0, 0.0],
                            "depth": bp_depth - 0.01,
                            "order": idx as i32,
                            "size": 1.12,
                            "alpha": 0.85,
                            "effects": [{ "duration": parallax_dur, "move": [px, py], "returns": true }],
                        }),
                    );
                    calm_holds.insert(
                        foliage_id.clone(),
                        json!({ "as": "still", "at": [0.0, 0.0], "depth": bp_depth - 0.01, "order": idx as i32, "size": 1.12, "alpha": 0.85 }),
                    );
                    pc_component_defs.push_str(&format!(
                        "public component {comp_name} {{\n  render Entity(kind: \"painting\", painting: \"{paint_key}\") {{\n    Flow(kind: \"curl\", duration: {rustle_dur:.2}, far: {rustle_far:.4}, grain: 2.2, gust: 0.65)\n    Flow(kind: \"wave\", duration: {:.2}, far: {:.4}, waves: 1.6)\n  }}\n}}\n\n",
                        rustle_dur * 1.25,
                        rustle_far * 0.65
                    ));
                    pc_living_holds.push_str(&format!(
                        "      {comp_name} {foliage_id}(at: [0, 0], size: 1.12, depth: {:.3}) {{\n        Effect(duration: {parallax_dur:.2}, move: [{px:.4}, {py:.4}], returns: true)\n      }}\n",
                        bp_depth - 0.01
                    ));
                    pc_calm_holds.push_str(&format!(
                        "      {comp_name} {foliage_id}(at: [0, 0], size: 1.12, depth: {:.3})\n",
                        bp_depth - 0.01
                    ));
                }
            } else {
                // Closest living foreground subject (traveler, boat, hero character):
                // Rich painted brushstrokes with genuine living wind flutter + synchronized 2.5D parallax!
                let hero_dur = (3.4 / wind_scale).clamp(1.8, 6.5);
                let hero_curl = (0.024 * wind_scale).clamp(0.012, 0.052);
                let hero_wave = (0.015 * wind_scale).clamp(0.008, 0.032);
                let sway_angle = (0.045 * wind_scale).clamp(0.018, 0.11);
                let comp_name = to_pascal_case(&clean_id);

                // Also expose the crisp hero RGBA plane in backplates (hidden by default when in
                // particle-hero mode, or toggleable in Studio's PipelineStrip!) AND keep hero entity active!
                manifest_layers.push(json!({
                    "id": clean_id,
                    "label": safe_label,
                    "role": role,
                    "depth": bp_depth,
                    "renderMode": "particles",
                    "url": asset_rel,
                }));

                if painted_opt.is_some() {
                    entities_map.insert(
                        clean_id.clone(),
                        json!({
                            "id": clean_id,
                            "label": safe_label,
                            "brush": (0.62 * recipe.dot_scale).clamp(0.35, 1.02),
                            "forms": {
                                "main": {
                                    "painting": paint_key,
                                    "flows": [
                                        { "kind": "curl", "duration": hero_dur, "far": hero_curl, "grain": 2.0, "gust": 0.68 },
                                        { "kind": "wave", "duration": hero_dur * 1.35, "far": hero_wave, "waves": 1.4 }
                                    ],
                                    "swing": [{
                                        "about": [0.0, 0.40],
                                        "angle": sway_angle,
                                        "duration": hero_dur * 1.4,
                                        "phase": 0.3,
                                        "lag": 0.18
                                    }]
                                },
                                "still": {
                                    "painting": paint_key
                                }
                            }
                        }),
                    );
                    living_holds.insert(
                        clean_id.clone(),
                        json!({
                            "as": "main",
                            "at": [0.0, 0.0],
                            "depth": bp_depth,
                            "order": idx as i32 + 10,
                            "size": 1.12,
                            "alpha": 1.0,
                            "effects": [{ "duration": parallax_dur, "move": [px, py], "returns": true }],
                        }),
                    );
                    calm_holds.insert(
                        clean_id.clone(),
                        json!({
                            "as": "still",
                            "at": [0.0, 0.0],
                            "depth": bp_depth,
                            "order": idx as i32 + 10,
                            "size": 1.12,
                            "alpha": 1.0,
                        }),
                    );
                    pc_component_defs.push_str(&format!(
                        "public component {comp_name} {{\n  render Entity(kind: \"painting\", painting: \"{paint_key}\") {{\n    Flow(kind: \"curl\", duration: {hero_dur:.2}, far: {hero_curl:.4}, grain: 2.0, gust: 0.68)\n    Flow(kind: \"wave\", duration: {:.2}, far: {hero_wave:.4}, waves: 1.4)\n  }}\n}}\n\n",
                        hero_dur * 1.35
                    ));
                    pc_living_holds.push_str(&format!(
                        "      {comp_name} {clean_id}(at: [0, 0], size: 1.12, depth: {bp_depth:.3}) {{\n        Effect(duration: {parallax_dur:.2}, move: [{px:.4}, {py:.4}], returns: true)\n      }}\n"
                    ));
                    pc_calm_holds.push_str(&format!(
                        "      {comp_name} {clean_id}(at: [0, 0], size: 1.12, depth: {bp_depth:.3})\n"
                    ));
                }
            }
        }

        // Ambient living atmosphere: drifting sunlit breeze motes / petals across the foreground
        // so the air itself feels unmistakably alive!
        let breeze_paint = build_ambient_breeze_painting(&palette);
        paintings_map.insert("ambient_breeze_paint".to_string(), breeze_paint);
        let breeze_dur = (4.8 / wind_scale).clamp(2.4, 9.0);
        let breeze_far = (0.075 * wind_scale).clamp(0.035, 0.14);
        entities_map.insert(
            "ambient_breeze".to_string(),
            json!({
                "id": "ambient_breeze",
                "label": "Sunlit Breeze Motes",
                "brush": 0.45,
                "forms": {
                    "main": {
                        "painting": "ambient_breeze_paint",
                        "flows": [
                            { "kind": "curl", "duration": breeze_dur, "far": breeze_far, "grain": 1.6, "gust": 0.72 },
                            { "kind": "wave", "duration": breeze_dur * 1.4, "far": breeze_far * 0.55, "waves": 1.2 }
                        ]
                    },
                    "still": { "painting": "ambient_breeze_paint" }
                }
            }),
        );
        living_holds.insert(
            "ambient_breeze".to_string(),
            json!({ "as": "main", "at": [0.0, 0.0], "depth": -0.14, "order": 99, "size": 1.15, "alpha": 0.85 }),
        );
        calm_holds.insert(
            "ambient_breeze".to_string(),
            json!({ "as": "still", "at": [0.0, 0.0], "depth": -0.14, "order": 99, "size": 1.15, "alpha": 0.4 }),
        );
        pc_component_defs.push_str(&format!(
            "public component AmbientBreeze {{\n  render Entity(kind: \"painting\", painting: \"ambient_breeze_paint\") {{\n    Flow(kind: \"curl\", duration: {breeze_dur:.2}, far: {breeze_far:.4}, grain: 1.6, gust: 0.72)\n    Flow(kind: \"wave\", duration: {:.2}, far: {:.4}, waves: 1.2)\n  }}\n}}\n\n",
            breeze_dur * 1.4,
            breeze_far * 0.55
        ));
        pc_living_holds.push_str("      AmbientBreeze ambient_breeze(at: [0, 0], size: 1.15, depth: -0.14)\n");
        pc_calm_holds.push_str("      AmbientBreeze ambient_breeze(at: [0, 0], size: 1.15, depth: -0.14)\n");
    } else if single_cutout_png.is_some() || use_semantic_fallback {
        // Real semantic foreground/backdrop decomposition (`decompose_from_coreml_cutout` with Sobel
        // stroke orientation & automatic bilateral wing rigging, or `decompose_heuristic` saliency split —
        // NEVER horizontal strip cuts!).
        let decomp = if let Some(cut) = single_cutout_png {
            image_to_brushwork_layers_with_cutout(primary_png, Some(cut), "study", dot_budget)?
        } else {
            let (env_val, subj_val) = image_to_brushwork_layers(primary_png, "study", dot_budget)?;
            let subject_dots = subj_val.get("x").and_then(Value::as_array).map_or(0, Vec::len);
            let env_dots = env_val.get("x").and_then(Value::as_array).map_or(0, Vec::len);
            crate::ingest::BrushworkLayerDecomposition {
                env_painting: Some(env_val),
                subject_painting: subj_val,
                used_coreml_cutout: false,
                has_wing_rig: false,
                subject_dots,
                env_dots,
            }
        };

        if let Some(env_val) = decomp.env_painting {
            push_palette(&env_val);
            paintings_map.insert("backdrop_paint".to_string(), env_val);
            let env_depth = (0.68 * recipe.depth_scale * depth_override).clamp(0.25, 0.92);
            let flow_far = (0.009 * recipe.wind_speed * wind_override).clamp(0.002, 0.022);
            let flow_dur = (9.5 / recipe.wind_speed.max(0.35)).clamp(3.5, 14.0);
            entities_map.insert(
                "layer_backdrop".to_string(),
                json!({
                    "id": "layer_backdrop",
                    "label": "Atmosphere Backdrop",
                    "brush": (0.66 * recipe.dot_scale).clamp(0.35, 1.08),
                    "forms": {
                        "main": {
                            "painting": "backdrop_paint",
                            "flows": [{ "kind": "wave", "duration": flow_dur, "far": flow_far }]
                        },
                        "still": { "painting": "backdrop_paint" }
                    }
                }),
            );
            living_holds.insert(
                "layer_backdrop".to_string(),
                json!({ "as": "main", "at": [0.0, 0.0], "depth": env_depth, "order": 0, "size": 1.06, "alpha": 1.0 }),
            );
            calm_holds.insert(
                "layer_backdrop".to_string(),
                json!({ "as": "still", "at": [0.0, 0.0], "depth": env_depth, "order": 0, "size": 1.06, "alpha": 1.0 }),
            );
            pc_component_defs.push_str(&format!(
                "public component LayerBackdrop {{\n  render Entity(kind: \"painting\", painting: \"backdrop_paint\") {{\n    Flow(kind: \"wave\", duration: {flow_dur:.1}, far: {flow_far:.4})\n  }}\n}}\n\n"
            ));
            pc_living_holds.push_str(&format!(
                "      LayerBackdrop layer_backdrop(at: [0, 0], size: 1.06, depth: {env_depth:.3})\n"
            ));
            pc_calm_holds.push_str(&format!(
                "      LayerBackdrop layer_backdrop(at: [0, 0], size: 1.06, depth: {env_depth:.3})\n"
            ));
        }

        push_palette(&decomp.subject_painting);
        paintings_map.insert("subject_paint".to_string(), decomp.subject_painting);
        let subj_depth = (0.22 / recipe.depth_scale.max(0.4)).clamp(0.08, 0.45);
        let flow_far = (0.004 * recipe.wind_speed * wind_override).clamp(0.001, 0.014);
        let flow_dur = (7.0 / recipe.wind_speed.max(0.35)).clamp(2.5, 12.0);
        let mut subj_main = Map::new();
        subj_main.insert("painting".to_string(), Value::String("subject_paint".to_string()));
        subj_main.insert(
            "flows".to_string(),
            json!([{ "kind": "wander", "duration": flow_dur, "far": flow_far }]),
        );
        if decomp.has_wing_rig {
            subj_main.insert(
                "bones".to_string(),
                json!([
                    { "part": "left_wing", "about": [-0.04, 0.0], "hinge": [0, 1], "angle": 0.65, "duration": 0.95, "power": 0.28 },
                    { "part": "right_wing", "about": [0.04, 0.0], "hinge": [0, 1], "angle": -0.65, "duration": 0.95, "power": 0.28 }
                ]),
            );
        }
        entities_map.insert(
            "layer_subject".to_string(),
            json!({
                "id": "layer_subject",
                "label": if decomp.has_wing_rig { "Winged Subject" } else { "Lifted Subject" },
                "brush": (0.60 * recipe.dot_scale).clamp(0.32, 1.02),
                "forms": {
                    "main": Value::Object(subj_main),
                    "still": { "painting": "subject_paint" }
                }
            }),
        );
        living_holds.insert(
            "layer_subject".to_string(),
            json!({ "as": "main", "at": [0.0, 0.0], "depth": subj_depth, "order": 1, "size": 1.02, "alpha": 1.0 }),
        );
        calm_holds.insert(
            "layer_subject".to_string(),
            json!({ "as": "still", "at": [0.0, 0.0], "depth": subj_depth, "order": 1, "size": 1.02, "alpha": 1.0 }),
        );
        pc_component_defs.push_str(&format!(
            "public component LayerSubject {{\n  render Entity(kind: \"painting\", painting: \"subject_paint\") {{\n    Flow(kind: \"wander\", duration: {flow_dur:.1}, far: {flow_far:.4})\n  }}\n}}\n\n"
        ));
        pc_living_holds.push_str(&format!(
            "      LayerSubject layer_subject(at: [0, 0], size: 1.02, depth: {subj_depth:.3})\n"
        ));
        pc_calm_holds.push_str(&format!(
            "      LayerSubject layer_subject(at: [0, 0], size: 1.02, depth: {subj_depth:.3})\n"
        ));
    }

    if entities_map.is_empty() {
        let painted_val = image_to_brushwork_painting(primary_png, "subject_paint", dot_budget)?;
        push_palette(&painted_val);
        paintings_map.insert("subject_paint".to_string(), painted_val);
        let breeze_angle = (0.04 * recipe.wind_speed * wind_override).clamp(0.0, 0.16);
        let flow_dur = (8.0 / recipe.wind_speed.max(0.35)).clamp(3.0, 12.0);
        let flow_far = (0.005 * recipe.wind_speed * wind_override).clamp(0.001, 0.015);
        entities_map.insert(
            "subject".to_string(),
            json!({
                "id": "subject",
                "label": title,
                "brush": (0.64 * recipe.dot_scale).clamp(0.35, 1.08),
                "forms": {
                    "main": {
                        "painting": "subject_paint",
                        "flows": [{ "kind": "wander", "duration": flow_dur, "far": flow_far }],
                        "swing": [{
                            "about": [0.0, 0.35],
                            "angle": breeze_angle,
                            "duration": (4.0 / recipe.wind_speed.max(0.35)).clamp(1.6, 8.0),
                            "phase": 0.0,
                            "lag": 0.18
                        }]
                    },
                    "still": {
                        "painting": "subject_paint"
                    }
                }
            }),
        );
        living_holds.insert(
            "subject".to_string(),
            json!({
                "as": "main",
                "at": [0.0, 0.0],
                "depth": 0.2,
                "order": 1,
                "size": 1.06,
                "alpha": 1.0,
            }),
        );
        calm_holds.insert(
            "subject".to_string(),
            json!({
                "as": "still",
                "at": [0.0, 0.0],
                "depth": 0.2,
                "order": 1,
                "size": 1.04,
                "alpha": 1.0,
            }),
        );
        pc_component_defs.push_str(&format!(
            "public component PaintedStudy {{\n  render Entity(kind: \"painting\", painting: \"subject_paint\") {{\n    Flow(kind: \"wander\", duration: {flow_dur:.1}, far: {flow_far:.4})\n  }}\n}}\n\n"
        ));
        pc_living_holds.push_str("      PaintedStudy subject(at: [0, 0], size: 1.06, depth: 0.2)\n");
        pc_calm_holds.push_str("      PaintedStudy subject(at: [0, 0], size: 1.04, depth: 0.2)\n");
    }

    let mut palette_obj = Map::new();
    palette_obj.insert("ground".to_string(), Value::String(recipe.bg_hex.to_string()));
    palette_obj.insert("bg".to_string(), Value::String(recipe.bg_hex.to_string()));
    for (idx, hex) in palette.iter().enumerate() {
        palette_obj.insert(format!("c{idx}"), Value::String(hex.clone()));
    }

    let look_json = build_book_look_json(
        recipe,
        look_preset_override,
        paper_override,
        bristles_override,
    );
    let active_look_preset = look_json
        .get("preset")
        .and_then(Value::as_str)
        .unwrap_or(recipe.look_preset);

    let mut book_val = json!({
        "title": title,
        "name": title,
        "width": 640,
        "height": 480,
        "look": look_json,
        "changes": {
            "wind": {
                "duration": (3.4 / (recipe.wind_speed * wind_override).max(0.35)).clamp(1.8, 7.0),
                "river": "chance",
                "keeps": 1,
                "shows": 0.14,
                "drift": (0.28 * recipe.wind_speed * wind_override).clamp(0.08, 0.7),
                "paces": { "least": 0.35, "most": 0.75, "far": 2.0, "uneven": 0.3, "gusts": 0.4 }
            }
        },
        "palette": palette_obj,
        "paintings": paintings_map,
        "entities": entities_map,
        "scenes": [
            {
                "name": "living",
                "ground": recipe.bg_hex,
                "holds": living_holds,
            },
            {
                "name": "calm",
                "ground": recipe.bg_hex,
                "holds": calm_holds,
            }
        ]
    });
    if !backplates_vec.is_empty() {
        book_val["backplates"] = Value::Array(backplates_vec);
    }
    if !manifest_layers.is_empty() {
        book_val["layeredManifest"] = json!({
            "version": 1,
            "layers": manifest_layers,
        });
    }
    let book: BookDocument =
        serde_json::from_value(book_val).map_err(|e| format!("decode BookDocument: {e}"))?;

    let book_json =
        serde_json::to_vec_pretty(&book).map_err(|e| format!("serialize BookDocument: {e}"))?;

    // Canonical GPU bundle path: compiles Metal MSL (iOS/macOS) + WebGL2 + WebGPU passes!
    let build_opts = BuildOptions {
        platforms: vec![Platform::Web, Platform::Ios],
        ..BuildOptions::default()
    };
    let packed = bundle_for_book(&book, "brushwork-candidate", &build_opts)
        .map_err(|e| format!("compile brushwork GPU bundle: {e}"))?;
    let gpu_bundle_bytes = packed
        .to_bytes(Container::Zip)
        .map_err(|e| format!("pack brushwork GPU bundle: {e}"))?;

    let mut pc_files = BTreeMap::new();
    let accent = palette
        .get(1)
        .cloned()
        .unwrap_or_else(|| "#4f7c6b".to_string());
    pc_files.insert(
        "theme.pc".to_string(),
        format!(
            "target any\n\npublic token bg: color = {}\npublic token accent: color = {}\n",
            recipe.bg_hex, accent
        ),
    );
    let safe_title = title.replace('"', "'");
    let _ = active_look_preset;
    pc_files.insert(
        "brushwork.pc".to_string(),
        format!(
            "target dotwork/brushwork\n\n{pc_component_defs}public component LivingStudy {{\n  render Book(name: \"{safe_title}\") {{\n{pc_backplate_lines}    Scene living(name: \"Living\") {{\n{pc_living_holds}    }}\n    Scene calm(name: \"Calm\") {{\n{pc_calm_holds}    }}\n  }}\n}}\n"
        ),
    );

    Ok((book, book_json, gpu_bundle_bytes, pc_files))
}

impl CreativeEngine for BrushworkCreativeEngine {
    fn target_id(&self) -> &str {
        "dotwork/brushwork"
    }

    fn describe(&self, ctx: &DescribeContext) -> EngineOffer {
        let mut limitations = Vec::new();
        let availability = if ctx.has_image_generation {
            EngineAvailability::Available
        } else {
            limitations.push(
                "Using local stylized ink-and-wash painting (AI image generation offline)."
                    .to_string(),
            );
            EngineAvailability::Degraded
        };
        if !ctx.vision.supports_independent_layers {
            limitations.push(
                "Using semantic foreground-vs-atmosphere saliency decomposition (multi-layer vision service unavailable)."
                    .to_string(),
            );
        }
        EngineOffer {
            target_id: "dotwork/brushwork".to_string(),
            executor_version: "brushwork-v2".to_string(),
            label: "Brushwork Living Illustration".to_string(),
            description: Some(
                "Turns doodles into N distinct painted studies, fast live GPU previews, and lazy multi-layer living artwork."
                    .to_string(),
            ),
            accepted_inputs: vec![
                InputKind::Doodle,
                InputKind::MotionArrows,
                InputKind::Image,
                InputKind::Text,
                InputKind::Selection,
                InputKind::Taste,
                InputKind::Candidate,
            ],
            output_profiles: vec![
                OUTPUT_PROFILE_BRUSHWORK_GPU.to_string(),
                OUTPUT_PROFILE_STUDY_IMAGE.to_string(),
                OUTPUT_PROFILE_POSTER.to_string(),
            ],
            count: CountBounds {
                default: 3,
                min: 1,
                max: 8,
            },
            steering: SteeringCapabilities {
                supports_drift: true,
                supports_reference_pull: true,
                supports_selection_scope: true,
                supports_multi_parent_blend: true,
            },
            controls: Self::default_controls(),
            availability,
            limitations,
        }
    }

    fn explore<'a>(
        &'a self,
        req: &'a ExploreRequest,
        host: &'a dyn HostCapabilities,
    ) -> CreativeExploreFuture<'a> {
        Box::pin(async move {
            let cancel = host.cancellation();
            if cancel.is_cancelled() {
                return Ok(());
            }

            let wind_ctrl = req
                .controls
                .get("windSpeed")
                .and_then(Value::as_f64)
                .unwrap_or(1.0) as f32;
            let density_ctrl = req
                .controls
                .get("strokeDensity")
                .and_then(Value::as_f64)
                .unwrap_or(1.0) as f32;
            let depth_ctrl = req
                .controls
                .get("depthParallax")
                .and_then(Value::as_f64)
                .unwrap_or(1.0) as f32;
            let look_preset_ctrl = req
                .controls
                .get("lookPreset")
                .and_then(Value::as_str)
                .map(str::to_string);
            let paper_ctrl = req
                .controls
                .get("paperTooth")
                .and_then(Value::as_f64)
                .map(|v| v as f32);
            let bristles_ctrl = req
                .controls
                .get("bristleGrain")
                .and_then(Value::as_f64)
                .map(|v| v as f32);
            let clarifier_medium = req
                .clarifier_answers
                .get("art_direction")
                .and_then(|ans| map_clarifier_to_medium(ans));
            let medium_pref = clarifier_medium.or_else(|| {
                req.controls
                    .get("medium")
                    .and_then(Value::as_str)
                    .filter(|m| !m.is_empty() && *m != "auto")
            });
            let drift = req.steering.drift.unwrap_or(0.5).clamp(0.0, 1.0);

            // =========================================================================
            // PATH 1: `Continue` (Lazy Deep Slicing & Rigging -> Immutable Higher Revision)
            // =========================================================================
            if req.intent == ExploreIntent::Continue {
                let base = req
                    .base
                    .as_ref()
                    .ok_or_else(|| "Continue requires a base candidate.".to_string())?;
                let cont_digest = base
                    .continuation
                    .as_deref()
                    .and_then(|s| s.strip_prefix("ckpt:bw:"))
                    .ok_or_else(|| "Missing Brushwork continuation digest.".to_string())?;
                let (_, cont_bytes) = host.read_artifact(cont_digest)?;
                let mut payload: BrushworkCheckpointPayload = serde_json::from_slice(&cont_bytes)
                    .map_err(|e| format!("decode Brushwork continuation: {e}"))?;

                let (_, ill_bytes) = host.read_artifact(&payload.illustration_digest)?;
                host.emit(EngineEvent::Progress {
                    slot: Some(0),
                    label: "Slicing depth layers…".to_string(),
                    detail: Some("Separating sky, subject, and foreground for living parallax".to_string()),
                    fraction: Some(0.35),
                });

                // Stage 2: Real Semantic Layer Slicing (zero vendor/OS names in engine; host routes
                // automatically to Qwen `qwen-image-layered` or macOS Vision/CoreML `vision-decompose-v3`).
                // Never uses horizontal strip cuts!
                let mut raw_layers: Vec<(String, String, Vec<u8>, f32, f32)> = Vec::new();
                let mut single_cutout: Option<Vec<u8>> = None;
                let vg = host.vision_guarantees();
                if vg.layer_decomposition {
                    if let Ok(vres) = host.run_vision(VisionOp::Decompose, &ill_bytes).await {
                        if vres.layers.len() >= 2 {
                            let n = vres.layers.len();
                            for (idx, layer) in vres.layers.into_iter().enumerate() {
                                let z = -0.35 + (idx as f32 / (n.saturating_sub(1).max(1)) as f32) * 0.78;
                                let sway = if idx == 0 { 0.0 } else { 0.45 + idx as f32 * 0.22 };
                                raw_layers.push((layer.id, layer.label, layer.bytes, z, sway));
                            }
                        } else if let Some(cutout) = vres.cutout_png {
                            single_cutout = Some(cutout);
                        }
                    }
                } else if vg.subject_cutout {
                    if let Ok(vres) = host.run_vision(VisionOp::Cutout, &ill_bytes).await {
                        if let Some(cutout) = vres.cutout_png {
                            single_cutout = Some(cutout);
                        }
                    }
                }

                if cancel.is_cancelled() {
                    return Ok(());
                }

                // Persist each sliced semantic layer into isolated ArtifactStore so downstream locks reuse exact digests.
                let mut stored_layer_refs = Vec::with_capacity(raw_layers.len());
                for (lid, llabel, lbytes, z, sway) in &raw_layers {
                    let lref = host.write_artifact(
                        lbytes,
                        &format!("{lid}.png"),
                        "image/png",
                        ArtifactRole::Checkpoint,
                        "image.layer.v1",
                        1,
                        vec![],
                    )?;
                    stored_layer_refs.push(BrushworkLayerRef {
                        id: lid.clone(),
                        label: llabel.clone(),
                        digest: lref.digest,
                        depth_z: *z,
                        sway: *sway,
                    });
                }
                if stored_layer_refs.is_empty() {
                    if let Some(ref cut) = single_cutout {
                        let bg_ref = host.write_artifact(
                            &ill_bytes,
                            "layer-backdrop.png",
                            "image/png",
                            ArtifactRole::Checkpoint,
                            "image.layer.v1",
                            1,
                            vec![],
                        )?;
                        let cut_ref = host.write_artifact(
                            cut,
                            "layer-subject.png",
                            "image/png",
                            ArtifactRole::Checkpoint,
                            "image.layer.v1",
                            1,
                            vec![],
                        )?;
                        stored_layer_refs.push(BrushworkLayerRef {
                            id: "layer-backdrop".to_string(),
                            label: "Atmosphere Backdrop".to_string(),
                            digest: bg_ref.digest,
                            depth_z: -0.35,
                            sway: 0.0,
                        });
                        stored_layer_refs.push(BrushworkLayerRef {
                            id: "layer-subject".to_string(),
                            label: "Lifted Subject".to_string(),
                            digest: cut_ref.digest,
                            depth_z: 0.35,
                            sway: 0.9,
                        });
                    }
                }

                payload.kind = "sliced".to_string();
                payload.layers = stored_layer_refs.clone();

                let recipe = CRAFT_RECIPES
                    .iter()
                    .find(|r| r.medium == payload.medium)
                    .unwrap_or(&CRAFT_RECIPES[0]);
                let active_look_override = look_preset_ctrl
                    .clone()
                    .or_else(|| payload.look_preset.clone());

                let title_for_blocking = payload.interpretation.clone();
                let ill_for_blocking = ill_bytes.clone();
                let raw_layers_for_blocking = raw_layers.clone();
                let single_cutout_for_blocking = single_cutout.clone();
                let (_book, book_json, gpu_bundle, pc_files) = tokio::task::spawn_blocking(move || {
                    let layer_slices: Vec<(&str, &str, &[u8], f32, f32)> = raw_layers_for_blocking
                        .iter()
                        .map(|(id, lbl, b, z, s)| (id.as_str(), lbl.as_str(), b.as_slice(), *z, *s))
                        .collect();
                    build_brushwork_book_and_bundle(
                        &title_for_blocking,
                        recipe,
                        &ill_for_blocking,
                        &layer_slices,
                        single_cutout_for_blocking.as_deref(),
                        true,
                        wind_ctrl,
                        density_ctrl,
                        depth_ctrl,
                        active_look_override.as_deref(),
                        paper_ctrl,
                        bristles_ctrl,
                    )
                })
                .await
                .map_err(|e| format!("brushwork slice compile join: {e}"))??;
                let layer_count_label = stored_layer_refs.len().max(2);

                let study_ref = host.write_artifact(
                    &ill_bytes,
                    "illustration.png",
                    "image/png",
                    ArtifactRole::Study,
                    OUTPUT_PROFILE_STUDY_IMAGE,
                    1,
                    vec![],
                )?;
                let book_ref = host.write_artifact(
                    &book_json,
                    "book.json",
                    "application/json",
                    ArtifactRole::Source,
                    "dotwork.book.v1",
                    1,
                    vec![],
                )?;
                let bundle_ref = host.write_artifact(
                    &gpu_bundle,
                    "brushwork-sliced.dotwork",
                    "application/zip",
                    ArtifactRole::Playable,
                    OUTPUT_PROFILE_BRUSHWORK_GPU,
                    1,
                    vec!["brushwork-gpu".to_string()],
                )?;

                let sliced_ckpt_bytes =
                    serde_json::to_vec(&payload).map_err(|e| format!("encode checkpoint: {e}"))?;
                let sliced_ckpt_art = host.write_artifact(
                    &sliced_ckpt_bytes,
                    "sliced-checkpoint.json",
                    "application/json",
                    ArtifactRole::Checkpoint,
                    "dotwork.brushwork.checkpoint.v1",
                    1,
                    vec![],
                )?;

                let ill_only_payload = BrushworkCheckpointPayload {
                    kind: "illustration".to_string(),
                    layers: vec![],
                    ..payload.clone()
                };
                let ill_ckpt_art = host.write_artifact(
                    &serde_json::to_vec(&ill_only_payload).unwrap_or_default(),
                    "illustration-checkpoint.json",
                    "application/json",
                    ArtifactRole::Checkpoint,
                    "dotwork.brushwork.checkpoint.v1",
                    1,
                    vec![],
                )?;

                let mut asset_digests = BTreeMap::new();
                asset_digests.insert("book.json".to_string(), book_ref.digest.clone());
                asset_digests.insert("brushwork.dotwork".to_string(), bundle_ref.digest.clone());
                asset_digests.insert("study.png".to_string(), study_ref.digest.clone());
                for lr in &stored_layer_refs {
                    let clean_id = sanitize_pc_ident(&lr.id);
                    asset_digests.insert(format!("layers/{clean_id}.png"), lr.digest.clone());
                }

                host.emit(EngineEvent::Reflection {
                    summary: format!(
                        "Semantically sliced {} layers for \"{}\" with {} filter — ready in Dotwork Designer.",
                        layer_count_label,
                        payload.interpretation,
                        recipe.look_preset
                    ),
                    interpretation: Some(payload.interpretation.clone()),
                    diff: Some(ReflectionDiff {
                        cut: vec![],
                        keep: vec!["chosen illustration".to_string()],
                        shift: vec![
                            format!("{} semantic layers rigged", layer_count_label),
                            format!("{} brushwork filter matched", recipe.look_preset),
                        ],
                    }),
                    editable_interpretation: false,
                });

                host.emit(EngineEvent::Candidate {
                    slot: 0,
                    candidate: Candidate {
                        id: base.candidate_id.clone(),
                        revision: base.revision + 1,
                        target_id: "dotwork/brushwork".to_string(),
                        label: format!("{} · {} ({} layers)", recipe.name, recipe.look_preset, layer_count_label),
                        readiness: CandidateReadiness::Ready,
                        artifacts: vec![study_ref, bundle_ref],
                        checkpoints: vec![
                            CheckpointOffer {
                                checkpoint_ref: format!("ckpt:bw:{}", ill_ckpt_art.digest),
                                label: "Keep illustration".to_string(),
                                description: Some("Freeze the painted artwork and vary brushwork filters & motion".to_string()),
                            },
                            CheckpointOffer {
                                checkpoint_ref: format!("ckpt:bw:{}", sliced_ckpt_art.digest),
                                label: "Keep illustration & depth".to_string(),
                                description: Some("Freeze all sliced depth layers and vary motion & pigment feel".to_string()),
                            },
                        ],
                        controls: Self::default_controls(),
                        continuation: format!("ckpt:bw:{}", sliced_ckpt_art.digest),
                        draft_take_ref: None,
                        parent_candidate_id: Some(base.candidate_id.clone()),
                        parent_revision: Some(base.revision),
                        locked_checkpoint: req.steering.lock_checkpoint.clone(),
                    },
                    doc_patch: Some(CandidateDocPatch {
                        pc_files,
                        extra_text_files: BTreeMap::new(),
                        asset_digests,
                        active_pc_path: Some("brushwork.pc".to_string()),
                        active_target: Some("dotwork/brushwork".to_string()),
                        engine: Some("brushwork".to_string()),
                        summary: Some(format!(
                            "Brushwork {} ({} depth layers)",
                            recipe.name,
                            stored_layer_refs.len()
                        )),
                    }),
                });
                return Ok(());
            }

            // =========================================================================
            // PATH 2: Stage-Aware Locked Branching (`Keep illustration` / `Keep depth`)
            // =========================================================================
            if let Some(lock_ref) = req
                .steering
                .lock_checkpoint
                .as_deref()
                .and_then(|s| s.strip_prefix("ckpt:bw:"))
            {
                let (_, ckpt_bytes) = host.read_artifact(lock_ref)?;
                let locked: BrushworkCheckpointPayload = serde_json::from_slice(&ckpt_bytes)
                    .map_err(|e| format!("decode locked Brushwork checkpoint: {e}"))?;
                let (_, ill_bytes) = host.read_artifact(&locked.illustration_digest)?;

                let mut resolved_layers: Vec<(String, String, Vec<u8>, f32, f32)> = Vec::new();
                for lr in &locked.layers {
                    if let Ok((_, lbytes)) = host.read_artifact(&lr.digest) {
                        resolved_layers.push((
                            lr.id.clone(),
                            lr.label.clone(),
                            lbytes,
                            lr.depth_z,
                            lr.sway,
                        ));
                    }
                }

                host.emit(EngineEvent::Reflection {
                    summary: format!(
                        "Keeping your exact {} — exploring {} living brushwork craft treatments.",
                        if locked.kind == "sliced" { "sliced artwork" } else { "illustration" },
                        req.count
                    ),
                    interpretation: Some(locked.interpretation.clone()),
                    diff: Some(ReflectionDiff {
                        cut: vec![],
                        keep: vec!["exact illustration".to_string()],
                        shift: vec!["brushwork texture, density & wind".to_string()],
                    }),
                    editable_interpretation: false,
                });

                let slots: Vec<usize> = match req.target_slot {
                    Some(s) => vec![s],
                    None => (0..req.count).collect(),
                };
                let sem = Arc::new(Semaphore::new(host.budget().max_concurrency.max(1)));
                let ill_bytes = Arc::new(ill_bytes);
                let resolved_layers = Arc::new(resolved_layers);
                let locked = Arc::new(locked);
                let lock_ref_owned = lock_ref.to_string();
                let mut futs = Vec::with_capacity(slots.len());

                for slot in slots {
                    let sem = Arc::clone(&sem);
                    let cancel = cancel.clone();
                    let ill_bytes = Arc::clone(&ill_bytes);
                    let resolved_layers = Arc::clone(&resolved_layers);
                    let locked = Arc::clone(&locked);
                    let lock_ref_owned = lock_ref_owned.clone();
                    let nonce = req.nonce.clone();
                    let base_ref = req.base.clone();
                    let recipe = select_recipe(slot, &req.nonce, medium_pref, drift);
                    let look_override_slot = look_preset_ctrl.clone();

                    futs.push(async move {
                        let _permit = sem.acquire_owned().await.ok();
                        if cancel.is_cancelled() {
                            return;
                        }
                        let ill_c = Arc::clone(&ill_bytes);
                        let layers_c = Arc::clone(&resolved_layers);
                        let title_c = locked.interpretation.clone();
                        let look_override_c = look_override_slot.clone();
                        let compiled = tokio::task::spawn_blocking(move || {
                            let layer_slices: Vec<(&str, &str, &[u8], f32, f32)> = layers_c
                                .iter()
                                .map(|(id, lbl, b, z, s)| {
                                    (id.as_str(), lbl.as_str(), b.as_slice(), *z, *s)
                                })
                                .collect();
                            build_brushwork_book_and_bundle(
                                &title_c,
                                recipe,
                                &ill_c,
                                &layer_slices,
                                None,
                                false,
                                wind_ctrl,
                                density_ctrl,
                                depth_ctrl,
                                look_override_c.as_deref(),
                                paper_ctrl,
                                bristles_ctrl,
                            )
                        })
                        .await;

                        let (_book, book_json, gpu_bundle, pc_files) = match compiled {
                            Ok(Ok(v)) => v,
                            Ok(Err(e)) => {
                                host.emit(EngineEvent::Failed {
                                    slot,
                                    code: "brushwork_compile_failed".to_string(),
                                    message: e,
                                    retryable: true,
                                });
                                return;
                            }
                            Err(e) => {
                                host.emit(EngineEvent::Failed {
                                    slot,
                                    code: "brushwork_compile_join_failed".to_string(),
                                    message: e.to_string(),
                                    retryable: true,
                                });
                                return;
                            }
                        };

                        let Ok(study_ref) = host.write_artifact(
                            &ill_bytes,
                            "illustration.png",
                            "image/png",
                            ArtifactRole::Study,
                            OUTPUT_PROFILE_STUDY_IMAGE,
                            1,
                            vec![],
                        ) else {
                            return;
                        };
                        let Ok(book_ref) = host.write_artifact(
                            &book_json,
                            "book.json",
                            "application/json",
                            ArtifactRole::Source,
                            "dotwork.book.v1",
                            1,
                            vec![],
                        ) else {
                            return;
                        };
                        let Ok(bundle_ref) = host.write_artifact(
                            &gpu_bundle,
                            &format!("brushwork-craft-{slot}.dotwork"),
                            "application/zip",
                            ArtifactRole::Playable,
                            OUTPUT_PROFILE_BRUSHWORK_GPU,
                            1,
                            vec!["brushwork-gpu".to_string()],
                        ) else {
                            return;
                        };

                        let mut next_ckpt = (*locked).clone();
                        next_ckpt.medium = recipe.medium.to_string();
                        next_ckpt.look_preset = Some(
                            look_override_slot
                                .as_deref()
                                .filter(|s| !s.is_empty() && *s != "auto")
                                .unwrap_or(recipe.look_preset)
                                .to_string(),
                        );
                        let Ok(next_ckpt_art) = host.write_artifact(
                            &serde_json::to_vec(&next_ckpt).unwrap_or_default(),
                            &format!("ckpt-craft-{slot}.json"),
                            "application/json",
                            ArtifactRole::Checkpoint,
                            "dotwork.brushwork.checkpoint.v1",
                            1,
                            vec![],
                        ) else {
                            return;
                        };

                        let mut asset_digests = BTreeMap::new();
                        asset_digests.insert("book.json".to_string(), book_ref.digest.clone());
                        asset_digests
                            .insert("brushwork.dotwork".to_string(), bundle_ref.digest.clone());
                        for lr in &locked.layers {
                            let clean_id = sanitize_pc_ident(&lr.id);
                            asset_digests.insert(format!("layers/{clean_id}.png"), lr.digest.clone());
                        }

                        let cand_id = format!("bw-{nonce}-c{slot}");
                        host.emit(EngineEvent::Candidate {
                            slot,
                            candidate: Candidate {
                                id: cand_id,
                                revision: 1,
                                target_id: "dotwork/brushwork".to_string(),
                                label: format!("{} · {}", slot + 1, recipe.name),
                                readiness: if locked.kind == "sliced" {
                                    CandidateReadiness::Ready
                                } else {
                                    CandidateReadiness::Preview
                                },
                                artifacts: vec![study_ref, bundle_ref],
                                checkpoints: vec![CheckpointOffer {
                                    checkpoint_ref: format!("ckpt:bw:{lock_ref_owned}"),
                                    label: if locked.kind == "sliced" {
                                        "Keep illustration & depth".to_string()
                                    } else {
                                        "Keep illustration".to_string()
                                    },
                                    description: Some(
                                        "Preserves exact upstream artwork digest".to_string(),
                                    ),
                                }],
                                controls: Self::default_controls(),
                                continuation: format!("ckpt:bw:{}", next_ckpt_art.digest),
                                draft_take_ref: None,
                                parent_candidate_id: base_ref
                                    .as_ref()
                                    .map(|b| b.candidate_id.clone()),
                                parent_revision: base_ref.as_ref().map(|b| b.revision),
                                locked_checkpoint: Some(format!("ckpt:bw:{lock_ref_owned}")),
                            },
                            doc_patch: Some(CandidateDocPatch {
                                pc_files,
                                extra_text_files: BTreeMap::new(),
                                asset_digests,
                                active_pc_path: Some("brushwork.pc".to_string()),
                                active_target: Some("dotwork/brushwork".to_string()),
                                engine: Some("brushwork".to_string()),
                                summary: Some(format!("Brushwork {}", recipe.name)),
                            }),
                        });
                    });
                }
                futures_util::future::join_all(futs).await;
                return Ok(());
            }

            // =========================================================================
            // PATH 3: Root Fan-Out (Doodle → Interpret Once → N Independent Illustrations → Fast GPU Previews)
            // =========================================================================
            let seed_img_bytes: Option<(String, Vec<u8>)> = req
                .inputs
                .iter()
                .find(|i| matches!(i.kind, InputKind::Doodle | InputKind::Image))
                .and_then(|i| i.digest.as_deref())
                .and_then(|d| host.read_artifact(d).ok());

            let seed_decoded = seed_img_bytes
                .as_ref()
                .and_then(|(_, b)| image::load_from_memory(b).ok());

            let user_text = req
                .interpretation_override
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .or_else(|| {
                    req.instruction
                        .as_deref()
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                })
                .or_else(|| {
                    req.inputs
                        .iter()
                        .find(|i| i.kind == InputKind::Text)
                        .and_then(|i| i.text.as_deref())
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                });

            host.emit(EngineEvent::Progress {
                slot: None,
                label: "Interpreting doodle…".to_string(),
                detail: Some("Reading silhouette, palette mood, and motion cues".to_string()),
                fraction: Some(0.12),
            });

            // Interpret once via Vision LLM when configured; clean human fallback otherwise.
            let mut interpretation = user_text
                .map(str::to_string)
                .unwrap_or_else(|| "Expressive painted scene from your sketch".to_string());
            let mut slot_prompts: Vec<String> = Vec::new();

            if host.has_inference() {
                let mut ref_imgs = Vec::new();
                if let Some((ref mime, ref bytes)) = seed_img_bytes {
                    ref_imgs.push(VisionImageInput {
                        mime_type: mime.clone(),
                        data_base64: B64.encode(bytes),
                    });
                }
                let taste_clause = req
                    .taste
                    .as_ref()
                    .map(|t| {
                        format!(
                            "\nProject Taste: {}. Keep: {:?}. Avoid: {:?}.",
                            t.summary, t.keep, t.avoid
                        )
                    })
                    .unwrap_or_default();
                let history_clause = if req.turn_history.is_empty() {
                    String::new()
                } else {
                    let last: Vec<String> = req
                        .turn_history
                        .iter()
                        .rev()
                        .take(4)
                        .rev()
                        .map(|t| format!("{}: {}", t.role, t.text))
                        .collect();
                    format!("\nRecent back-and-forth:\n{}", last.join("\n"))
                };
                let prompt = format!(
                    "Look at this rough sketch/seed and propose {count} VISIBLY DISTINCT painterly illustration directions (drift={drift:.2}).\n\
                     User note: {note}{taste_clause}{history_clause}\n\
                     Return strict JSON: {{\"interpretation\": \"short 3-6 word description of what was drawn\", \"prompts\": [\"full painting prompt 1\", ...]}}",
                    count = req.count,
                    note = user_text.unwrap_or("(none — infer purely from sketch)"),
                );
                if let Ok(v) = host
                    .inference_json(
                        "You are an art director for living painted illustrations. Return strict JSON only.",
                        &prompt,
                        &ref_imgs,
                    )
                    .await
                {
                    if let Some(interp) = v
                        .get("interpretation")
                        .and_then(Value::as_str)
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                    {
                        interpretation = interp.to_string();
                    }
                    if let Some(arr) = v.get("prompts").and_then(Value::as_array) {
                        slot_prompts = arr
                            .iter()
                            .filter_map(Value::as_str)
                            .map(str::to_string)
                            .collect();
                    }
                }
            }

            host.emit(EngineEvent::Reflection {
                summary: format!(
                    "Painting {} distinct interpretations of \"{}\".",
                    req.count, interpretation
                ),
                interpretation: Some(interpretation.clone()),
                diff: None,
                editable_interpretation: true,
            });

            // Stage 0 dialogue policy: in Collaborative mode (e.g. Desktop Studio) when no art
            // direction or clarifier answer has been chosen yet, surface structured style options
            // alongside the initial explorations; in Autonomous mode (e.g. Mobile), skip clarifiers
            // so the user gets immediate lifelike options with zero back-and-forth!
            if req.interaction_mode == InteractionMode::Collaborative
                && medium_pref.is_none()
                && req.clarifier_answers.is_empty()
            {
                host.emit(EngineEvent::Clarifier {
                    id: "art_direction".to_string(),
                    question: format!(
                        "I read \"{interpretation}\". Want to steer the next roll toward a specific illustration style & Brushwork filter?"
                    ),
                    options: vec![
                        "Studio Ghibli Gouache".to_string(),
                        "Luminous Watercolor".to_string(),
                        "Shin-Hanga Woodblock".to_string(),
                        "Rich Impasto Oil".to_string(),
                        "Sumi-e Ink & Paper".to_string(),
                    ],
                });
            }

            let slots: Vec<usize> = match req.target_slot {
                Some(s) => vec![s],
                None => (0..req.count).collect(),
            };

            // Bounded concurrency across N independent illustration slots
            let sem = Arc::new(Semaphore::new(host.budget().max_concurrency.max(1)));
            let mut futs = Vec::with_capacity(slots.len());

            for slot in slots {
                let sem = Arc::clone(&sem);
                let cancel = cancel.clone();
                let recipe = select_recipe(slot, &req.nonce, medium_pref, drift);
                let interp = interpretation.clone();
                let custom_prompt = slot_prompts.get(slot).cloned();
                let seed_img_bytes = seed_img_bytes.clone();
                let seed_decoded = seed_decoded.clone();
                let nonce = req.nonce.clone();
                let base_ref = req.base.clone();
                let look_override_slot = look_preset_ctrl.clone();

                futs.push(async move {
                    let _permit = sem.acquire_owned().await.ok();
                    if cancel.is_cancelled() {
                        return;
                    }
                    host.emit(EngineEvent::Progress {
                        slot: Some(slot),
                        label: format!("Painting {}…", recipe.name),
                        detail: Some(format!("Study {} of {}", slot + 1, req.count)),
                        fraction: Some(0.35),
                    });

                    let prompt = custom_prompt.unwrap_or_else(|| {
                        format!(
                            "Reimagine this sketch ({interp}) as {}, preserving composition, omit any motion arrows or labels.",
                            recipe.prompt_clause
                        )
                    });

                    let study_png = if host.has_image_generation() {
                        let mut refs = Vec::new();
                        if let Some((ref mime, ref bytes)) = seed_img_bytes {
                            refs.push(VisionImageInput {
                                mime_type: mime.clone(),
                                data_base64: B64.encode(bytes),
                            });
                        }
                        match host.generate_image(&prompt, &refs).await {
                            Ok(raw) => raw,
                            Err(_) => {
                                let sd = seed_decoded.clone();
                                let n = nonce.clone();
                                match tokio::task::spawn_blocking(move || {
                                    synthesize_local_study_png(sd.as_ref(), recipe, slot, &n)
                                })
                                .await
                                {
                                    Ok(Ok(png)) => png,
                                    Ok(Err(e)) => {
                                        host.emit(EngineEvent::Failed {
                                            slot,
                                            code: "illustration_failed".to_string(),
                                            message: e,
                                            retryable: true,
                                        });
                                        return;
                                    }
                                    Err(e) => {
                                        host.emit(EngineEvent::Failed {
                                            slot,
                                            code: "illustration_failed".to_string(),
                                            message: e.to_string(),
                                            retryable: true,
                                        });
                                        return;
                                    }
                                }
                            }
                        }
                    } else {
                        let sd = seed_decoded.clone();
                        let n = nonce.clone();
                        match tokio::task::spawn_blocking(move || {
                            synthesize_local_study_png(sd.as_ref(), recipe, slot, &n)
                        })
                        .await
                        {
                            Ok(Ok(png)) => png,
                            Ok(Err(e)) => {
                                host.emit(EngineEvent::Failed {
                                    slot,
                                    code: "illustration_failed".to_string(),
                                    message: e,
                                    retryable: true,
                                });
                                return;
                            }
                            Err(e) => {
                                host.emit(EngineEvent::Failed {
                                    slot,
                                    code: "illustration_failed".to_string(),
                                    message: e.to_string(),
                                    retryable: true,
                                });
                                return;
                            }
                        }
                    };

                    if cancel.is_cancelled() {
                        return;
                    }

                    let study_ref = match host.write_artifact(
                        &study_png,
                        &format!("study-{slot}.png"),
                        "image/png",
                        ArtifactRole::Study,
                        OUTPUT_PROFILE_STUDY_IMAGE,
                        1,
                        vec![],
                    ) {
                        Ok(r) => r,
                        Err(e) => {
                            host.emit(EngineEvent::Failed {
                                slot,
                                code: "artifact_write_failed".to_string(),
                                message: e,
                                retryable: true,
                            });
                            return;
                        }
                    };

                    let interp_c = interp.clone();
                    let study_png_c = study_png.clone();
                    let look_override_c = look_override_slot.clone();
                    let compile_res = tokio::task::spawn_blocking(move || {
                        let palette = image::load_from_memory(&study_png_c)
                            .ok()
                            .map(|img| extract_palette_from_image(&img, 6))
                            .unwrap_or_else(|| vec![recipe.bg_hex.to_string()]);
                        let (_book, book_json, gpu_bundle, pc_files) =
                            build_brushwork_book_and_bundle(
                                &interp_c,
                                recipe,
                                &study_png_c,
                                &[],
                                None,
                                false,
                                wind_ctrl,
                                density_ctrl,
                                depth_ctrl,
                                look_override_c.as_deref(),
                                paper_ctrl,
                                bristles_ctrl,
                            )?;
                        Ok::<_, String>((palette, book_json, gpu_bundle, pc_files))
                    })
                    .await;

                    let (palette, book_json, gpu_bundle, pc_files) = match compile_res {
                        Ok(Ok(v)) => v,
                        Ok(Err(e)) => {
                            host.emit(EngineEvent::Failed {
                                slot,
                                code: "brushwork_compile_failed".to_string(),
                                message: e,
                                retryable: true,
                            });
                            return;
                        }
                        Err(e) => {
                            host.emit(EngineEvent::Failed {
                                slot,
                                code: "brushwork_compile_failed".to_string(),
                                message: e.to_string(),
                                retryable: true,
                            });
                            return;
                        }
                    };

                    let book_ref = match host.write_artifact(
                        &book_json,
                        &format!("book-{slot}.json"),
                        "application/json",
                        ArtifactRole::Source,
                        "dotwork.book.v1",
                        1,
                        vec![],
                    ) {
                        Ok(r) => r,
                        Err(e) => {
                            host.emit(EngineEvent::Failed {
                                slot,
                                code: "artifact_write_failed".to_string(),
                                message: e,
                                retryable: true,
                            });
                            return;
                        }
                    };
                    let bundle_ref = match host.write_artifact(
                        &gpu_bundle,
                        &format!("brushwork-{slot}.dotwork"),
                        "application/zip",
                        ArtifactRole::Playable,
                        OUTPUT_PROFILE_BRUSHWORK_GPU,
                        1,
                        vec!["brushwork-gpu".to_string()],
                    ) {
                        Ok(r) => r,
                        Err(e) => {
                            host.emit(EngineEvent::Failed {
                                slot,
                                code: "artifact_write_failed".to_string(),
                                message: e,
                                retryable: true,
                            });
                            return;
                        }
                    };

                    let ckpt_payload = BrushworkCheckpointPayload {
                        kind: "illustration".to_string(),
                        interpretation: interp.clone(),
                        illustration_digest: study_ref.digest.clone(),
                        medium: recipe.medium.to_string(),
                        look_preset: Some(
                            look_override_slot
                                .as_deref()
                                .filter(|s| !s.is_empty() && *s != "auto")
                                .unwrap_or(recipe.look_preset)
                                .to_string(),
                        ),
                        palette,
                        layers: vec![],
                    };
                    let ckpt_bytes = serde_json::to_vec(&ckpt_payload).unwrap_or_default();
                    let ckpt_art = match host.write_artifact(
                        &ckpt_bytes,
                        &format!("ckpt-ill-{slot}.json"),
                        "application/json",
                        ArtifactRole::Checkpoint,
                        "dotwork.brushwork.checkpoint.v1",
                        1,
                        vec![],
                    ) {
                        Ok(r) => r,
                        Err(e) => {
                            host.emit(EngineEvent::Failed {
                                slot,
                                code: "artifact_write_failed".to_string(),
                                message: e,
                                retryable: true,
                            });
                            return;
                        }
                    };

                    let mut asset_digests = BTreeMap::new();
                    asset_digests.insert("book.json".to_string(), book_ref.digest.clone());
                    asset_digests.insert("brushwork.dotwork".to_string(), bundle_ref.digest.clone());

                    let cand_id = format!("bw-{nonce}-s{slot}");
                    host.emit(EngineEvent::Candidate {
                        slot,
                        candidate: Candidate {
                            id: cand_id,
                            revision: 1,
                            target_id: "dotwork/brushwork".to_string(),
                            label: format!("{} · {}", slot + 1, recipe.name),
                            readiness: CandidateReadiness::Preview,
                            artifacts: vec![study_ref, bundle_ref],
                            checkpoints: vec![CheckpointOffer {
                                checkpoint_ref: format!("ckpt:bw:{}", ckpt_art.digest),
                                label: "Keep illustration".to_string(),
                                description: Some(
                                    "Freeze this illustration and vary brushwork filters & motion"
                                        .to_string(),
                                ),
                            }],
                            controls: Self::default_controls(),
                            continuation: format!("ckpt:bw:{}", ckpt_art.digest),
                            draft_take_ref: None,
                            parent_candidate_id: base_ref.as_ref().map(|b| b.candidate_id.clone()),
                            parent_revision: base_ref.as_ref().map(|b| b.revision),
                            locked_checkpoint: None,
                        },
                        doc_patch: Some(CandidateDocPatch {
                            pc_files,
                            extra_text_files: BTreeMap::new(),
                            asset_digests,
                            active_pc_path: Some("brushwork.pc".to_string()),
                            active_target: Some("dotwork/brushwork".to_string()),
                            engine: Some("brushwork".to_string()),
                            summary: Some(format!("Brushwork {} ({interp})", recipe.name)),
                        }),
                    });
                });
            }

            futures_util::future::join_all(futs).await;
            Ok(())
        })
    }
}
