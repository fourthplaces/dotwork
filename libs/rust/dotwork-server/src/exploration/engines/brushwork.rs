//! Brushwork Living Illustration [`CreativeEngine`] (`dotwork/brushwork`).
//!
//! Completely encapsulated behind the universal 2-verb seam (`describe` + `explore`):
//! - Zero dependency on `SessionStore`, Studio chat chrome, or vendor provider names.
//! - Root exploration (`Generate`): interprets seed doodle once → fans out `N` independent
//!   illustrated studies (bounded concurrency, per-slot isolation) → builds fast living
//!   Brushwork GPU previews packaged via canonical `dotwork_compiler::export::bundle_for_book`
//!   (containing compiled Metal MSL + WebGPU/WebGL2 passes for native iOS & Web playback!).
//! - Lazy enhancement (`Continue`, `fidelity: Full`): calls Hero-guided `host.peel_hero` first
//!   (exact `<role>_<n>` layers), then falls back to blind `host.run_vision` (`Decompose` /
//!   `Cutout`) and finally the semantic saliency split (degrading cleanly when offline or on Linux
//!   without CoreML). Scenery becomes parallax `Backplate`s; explicit actors (tree / trunk / canopy /
//!   character / bird / butterfly) are rigged via `rig::rig_painting` into living painted entities
//!   whose swing data drives BOTH the native book and the Paperclip `Bone`/`Joint` source. Emits an
//!   immutable higher revision (`r2`/`r3`) without rug-pulling the inspected preview; an already
//!   sliced base reuses its immutable layer digests instead of re-peeling.
//! - Autonomous one-shot (`Generate`, `fidelity: Full`): doodle → illustration → peel → rigged
//!   playable in one request (bounded concurrency, cancellation-aware, same fallback chain).
//!   `fidelity: Preview` stays the cheap single-plane path (no vision calls).
//! - Stage-aware locking (`lock_checkpoint`):
//!   - `Keep illustration`: verifiably reuses the exact upstream illustration digest and varies
//!     downstream brushwork craft (`N` distinct filter/density/parallax/wind interpretations).
//!   - `Keep illustration & depth`: verifiably reuses the exact sliced layer manifest and varies
//!     living motion & brushwork treatment.

mod actors;
mod rig;
mod sketch;

use std::collections::BTreeMap;
use std::io::Cursor;
use std::sync::Arc;
use std::time::{Duration, Instant};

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
    ArtifactRef, ArtifactRole, Candidate, CandidateDocPatch, CandidateReadiness, CandidateRef,
    CheckpointOffer, ControlEffect, ControlOption, CountBounds, CreativeEngine,
    CreativeExploreFuture, DescribeContext, EngineAvailability, EngineControlKind,
    EngineControlSpec, EngineEvent, EngineOffer, ExecutionBudget, ExploreFidelity, ExploreIntent,
    ExploreRequest, HostCapabilities, InputKind, InteractionMode, ReflectionDiff,
    SteeringCapabilities,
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
fn build_ambient_breeze_painting(_palette: &[String]) -> Value {
    // Pure sunlit warm cream & golden petal tones (never dark shadows in the sky!)
    let warm_palette: Vec<String> = vec![
        "#fffaf0".to_string(),
        "#fcecc2".to_string(),
        "#f9dfa2".to_string(),
        "#fff5dc".to_string(),
    ];
    let count = 48usize;
    let mut xs = Vec::with_capacity(count);
    let mut ys = Vec::with_capacity(count);
    let mut cs = Vec::with_capacity(count);
    let mut angles = Vec::with_capacity(count);
    let mut widths = Vec::with_capacity(count);
    let mut lengths = Vec::with_capacity(count);
    // Per-dot radius scale ("s") and opacity ("o") keep the motes small and faint so they read
    // as drifting pollen rather than bright white dots over the hillside and hair.
    let mut scales = Vec::with_capacity(count);
    let mut opacities = Vec::with_capacity(count);
    let mut state: u32 = 0x51a7_3c91;
    let mut next_u32 = || -> u32 {
        state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        state
    };
    for i in 0..count {
        let rx = (next_u32() % 600) + 20;
        let ry = (next_u32() % 410) + 40;
        xs.push(rx);
        ys.push(ry);
        cs.push(i % warm_palette.len());
        angles.push(12 + (i % 14) as i32);
        widths.push(3 + (i % 2) as u32);
        lengths.push(4 + (i % 3) as u32);
        // Deterministic per-index variation: s in [0.30, 0.50], o in [0.18, 0.36].
        scales.push(0.30 + 0.20 * ((i * 7) % 11) as f32 / 10.0);
        opacities.push(0.18 + 0.18 * ((i * 5) % 13) as f32 / 12.0);
    }
    json!({
        "picture": "ambient_breeze_paint",
        "width": 640,
        "height": 480,
        "painted": 0.18,
        "palette": warm_palette,
        "x": xs,
        "y": ys,
        "c": cs,
        "a": angles,
        "w": widths,
        "rl": lengths,
        "s": scales,
        "o": opacities,
    })
}

/// Build a crisp, two-winged painted Studio Ghibli butterfly with explicit bilateral wing parts
/// (`["body", "leftWing", "rightWing"]`) so Paperclip `Swing(part: "leftWing" / "rightWing", hinge: [0, 1], ...)`
/// flaps each wing in true 3D around the thorax spine.
fn build_butterfly_painting(picture_name: &str, primary: &str, accent: &str, rim: &str) -> Value {
    let palette = vec![
        "#2d241e".to_string(), // 0: slender thorax & dark wing trim
        primary.to_string(),   // 1: main wing body
        accent.to_string(),    // 2: sunlit inner wing glow
        rim.to_string(),       // 3: delicate wing spot / highlight
    ];
    let mut xs: Vec<u32> = Vec::new();
    let mut ys: Vec<u32> = Vec::new();
    let mut cs: Vec<usize> = Vec::new();
    let mut ps: Vec<usize> = Vec::new(); // 0=body, 1=leftWing, 2=rightWing
    let mut angles: Vec<i32> = Vec::new();
    let mut widths: Vec<u32> = Vec::new();
    let mut lengths: Vec<u32> = Vec::new();

    // Slender central body (x = 80, y = 42..80)
    for k in 0..9 {
        xs.push(80);
        ys.push(42 + k * 4);
        cs.push(0);
        ps.push(0);
        angles.push(90);
        widths.push(4);
        lengths.push(6);
    }

    // Symmetric left (side = -1, part = 1) and right (side = +1, part = 2) forewing + hindwing
    for (side, part_idx) in [(-1.0f32, 1usize), (1.0f32, 2usize)] {
        // Upper forewing: sweeping teardrop lobe from spine outward & slightly upward
        for row in 0..7 {
            let v = row as f32 / 6.0; // 0 = upper edge, 1 = mid hinge
            let reach = (18.0 + 48.0 * (1.0 - (v - 0.32).abs() * 1.35).clamp(0.15, 1.0)) as usize;
            let cols = (reach / 8).clamp(2, 6);
            for col in 1..=cols {
                let u = col as f32 / cols as f32;
                let dx = side * (6.0 + u * reach as f32);
                let dy = -34.0 + v * 36.0 - u * 10.0 * (1.0 - v);
                let x = (80.0 + dx).clamp(4.0, 156.0) as u32;
                let y = (60.0 + dy).clamp(4.0, 116.0) as u32;
                let color = if u > 0.86 {
                    0 // delicate dark wing margin
                } else if u > 0.65 && row % 2 == 0 {
                    3 // highlight spot
                } else if u < 0.42 {
                    2 // sunlit warm inner glow
                } else {
                    1
                };
                xs.push(x);
                ys.push(y);
                cs.push(color);
                ps.push(part_idx);
                angles.push(if side < 0.0 { -22 } else { 22 });
                widths.push(6);
                lengths.push(9);
            }
        }
        // Lower hindwing: rounded lobe trailing slightly downward
        for row in 0..5 {
            let v = row as f32 / 4.0;
            let reach = (14.0 + 32.0 * (1.0 - (v - 0.35).abs() * 1.4).clamp(0.2, 1.0)) as usize;
            let cols = (reach / 8).clamp(2, 4);
            for col in 1..=cols {
                let u = col as f32 / cols as f32;
                let dx = side * (5.0 + u * reach as f32);
                let dy = 6.0 + v * 32.0 + u * 6.0;
                let x = (80.0 + dx).clamp(4.0, 156.0) as u32;
                let y = (60.0 + dy).clamp(4.0, 116.0) as u32;
                let color = if u > 0.85 { 0 } else if u < 0.45 { 2 } else { 1 };
                xs.push(x);
                ys.push(y);
                cs.push(color);
                ps.push(part_idx);
                angles.push(if side < 0.0 { 24 } else { -24 });
                widths.push(5);
                lengths.push(8);
            }
        }
    }

    json!({
        "picture": picture_name,
        "width": 160,
        "height": 120,
        "painted": 0.42,
        "palette": palette,
        "parts": ["body", "leftWing", "rightWing"],
        "x": xs,
        "y": ys,
        "c": cs,
        "p": ps,
        "a": angles,
        "w": widths,
        "rl": lengths,
    })
}

/// Infer the physical multiplane role from semantic layer metadata.
///
/// Exact Hero-peel ids (`sky_base_0`, `clouds_1`, `far_2`, `mid_3`, `light_4`, `near_5`,
/// `tree_6` / `trunk_N` / `canopy_N`, `character_7`, `bird_8`, `butterfly_9`, `foreground_10`)
/// win first. Otherwise fuzzy legacy names (`layer_01_sky_base`, `layer_02_clouds_drift`,
/// `layer_03_far_valley_hills`, `layer_04_mid_cottage`, `layer_05_light_cottage_windows`,
/// `layer_06_near_meadow_hill`, `layer_07_foliage_oak_tree` → `tree`,
/// `layer_08_subject_traveler` → `character`, `layer_09_foreground_wildflowers`), falling back
/// to back-to-front depth ordering for generic numbered layers.
fn infer_multiplane_role(layer_id: &str, layer_label: &str, idx: usize, n_layers: usize) -> &'static str {
    if let Some(exact) = actors::exact_peel_role(layer_id) {
        return exact;
    }
    let hay = format!("{} {}", layer_id, layer_label).to_ascii_lowercase();
    if hay.contains("sky_base") || hay.contains("sky base") {
        return "sky_base";
    }
    if hay.contains("cloud") {
        return "clouds";
    }
    if hay.contains("sky") {
        return "sky";
    }
    if hay.contains("light") || hay.contains("window") || hay.contains("lantern") || hay.contains("glow") {
        return "light";
    }
    if hay.contains("foreground") || hay.contains("wildflower") || hay.contains("grass") {
        return "foreground";
    }
    if let Some(actor) = actors::fuzzy_actor_role(&hay) {
        return actor;
    }
    if hay.contains("foliage") || hay.contains("tree") || hay.contains("oak") || hay.contains("canopy") {
        return "foliage";
    }
    if hay.contains("subject") || hay.contains("traveler") || hay.contains("person") || hay.contains("character") || hay.contains("instance") {
        return "subject";
    }
    if hay.contains("near") || hay.contains("first_hill") || hay.contains("near_meadow") {
        return "near";
    }
    if hay.contains("far") || hay.contains("valley") || hay.contains("mountain") {
        return "far";
    }
    if hay.contains("mid") || hay.contains("cottage") || hay.contains("house") || hay.contains("hill") || hay.contains("meadow") {
        return "mid";
    }
    if idx == 0 {
        "sky"
    } else if n_layers >= 2 && idx == n_layers - 1 {
        "subject"
    } else if idx == 1 && n_layers >= 4 {
        "far"
    } else if idx + 2 == n_layers && n_layers >= 4 {
        "foliage"
    } else {
        "mid"
    }
}

/// Measure the normalized vertical span `(top_y, bottom_y)` of opaque pixels (`alpha > 128`) in an
/// RGBA PNG so bottom-anchored wind sway locks roots/boots/stems to their exact physical ground row.
fn measure_layer_vertical_span(layer_bytes: &[u8]) -> (f32, f32) {
    let Ok(img) = image::load_from_memory(layer_bytes) else {
        return (0.0, 0.90);
    };
    let rgba = img.to_rgba8();
    let (w, h) = rgba.dimensions();
    if w == 0 || h == 0 {
        return (0.0, 0.90);
    }
    let mut top = h;
    let mut bottom = 0u32;
    let mut found = false;
    for y in 0..h {
        let mut row_hits = 0u32;
        for x in (0..w).step_by(2) {
            if rgba.get_pixel(x, y)[3] > 128 {
                row_hits += 1;
                if row_hits >= 2 {
                    break;
                }
            }
        }
        if row_hits >= 2 {
            if !found {
                top = y;
                found = true;
            }
            bottom = y;
        }
    }
    if !found {
        return (0.0, 0.90);
    }
    let hf = h as f32;
    ((top as f32 / hf).clamp(0.0, 0.98), ((bottom + 1) as f32 / hf).clamp(0.15, 1.0))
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
/// - Explicit actor layers (`tree` / `trunk` / `canopy` / `character` / `bird` / `butterfly`) are
///   rigged with `rig::rig_painting` into dense, stable painted entities (NO plane underneath):
///   the same normalized swing array feeds `forms.main.swing` in the native book and
///   `Bone(...) { Joint(...) }` in `brushwork.pc`. Unriggable actor layers degrade to planes.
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
) -> Result<BrushworkBuild, String> {
    let mut rigged_actors: Vec<String> = Vec::new();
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

    fn push_palette(palette: &mut Vec<String>, painted_val: &Value) {
        if let Some(arr) = painted_val.get("palette").and_then(Value::as_array) {
            for c in arr.iter().filter_map(Value::as_str) {
                if !palette.iter().any(|p| p == c) {
                    palette.push(c.to_string());
                }
            }
        }
    }

    let wind_scale = (recipe.wind_speed * wind_override).clamp(0.25, 2.5);
    let parallax_dur = (10.5 / wind_scale.max(0.45)).clamp(5.0, 18.0);
    let depth_mul = (recipe.depth_scale * depth_override).clamp(0.3, 2.2);

    if !layers.is_empty() {
        // Clean, physically grounded multiplane choreography for Qwen-Image-Layered (4-6 RGBA
        // layers) or CoreML slices:
        // - Every SCENERY layer renders as a crisp, full-resolution GPU `Backplate(...)` on its true
        //   depth plane on web (no `curl` smearing), plus a dense stratified painting in `book.json`
        //   for native Metal. Rigged ACTOR layers are painted entities only (no plane underneath).
        // - Dots are a weighted per-role budget (`actors::layer_dot_budgets`), scaled by density.
        // - Motion is physically matched to semantic role:
        //   * `sky`     -> slow serene cloud drift + far parallax (0 sway)
        //   * `far/mid` -> rock-solid grounded hills/cottages (0 sway, medium parallax)
        //   * `foliage` -> bottom-anchored wind sway (`sway: [amp, freq, anchorY]`, roots planted!)
        //   * `subject` -> crisp full-res figure, feet planted, subtle natural cloak/hair breeze!
        let n_layers = layers.len();
        let declared_roles: Vec<&'static str> = layers
            .iter()
            .enumerate()
            .map(|(idx, (id, label, ..))| infer_multiplane_role(id, label, idx, n_layers))
            .collect();
        // A Hero-peel plan names its actors explicitly; decorative meadow butterflies are only
        // for legacy (unplanned) meadow scenes, never for unrelated planned scenes.
        let is_planned_scene = layers
            .iter()
            .any(|(id, ..)| actors::exact_peel_role(id).is_some());
        // Weighted per-layer dot budgets (broad sky/scenery dense, attached lights tiny), shared by
        // actors and scenery planes so the whole scene stays under the cap.
        let layer_budgets = actors::layer_dot_budgets(&declared_roles, density_override);
        // Track the immediately preceding structural layer's id, parallax & depth so attached light
        // overlays (e.g. `cottage_windows`) stay 100% pixel-locked to their parent building!
        let mut last_mid_parallax: Option<(String, f32, f32, f32)> = None;
        // `(parent root id, attached light id)` for every light that shares a mid's parallax.
        let mut attached_lights: Vec<(String, String)> = Vec::new();
        for (idx, (layer_id, layer_label, layer_bytes, _depth_z, _sway)) in layers.iter().enumerate()
        {
            let clean_id = sanitize_pc_ident(layer_id);
            let paint_key = format!("{clean_id}_paint");
            let asset_rel = format!("assets/layers/{clean_id}.png");
            let declared_role = declared_roles[idx];
            let layer_budget = layer_budgets[idx];

            // Living rigged actor: painted entity only — NO backplate underneath (no double render).
            if let Some(kind) = actors::actor_rig_kind(declared_role) {
                if let Some((painting, swing)) =
                    rig_layer_actor(kind, layer_bytes, &paint_key, layer_budget, wind_scale)
                {
                    let depth = actors::actor_depth(declared_role);
                    let travel = actors::actor_travel(declared_role, wind_scale);
                    // Native keeps the plane-matched size; web matches the backplate projection at rest.
                    let size = 1.12_f32;
                    let web_size =
                        actors::web_actor_hold_size(size, depth, actors::layer_aspect(layer_bytes));
                    let brush = (actors::layer_brush_factor(declared_role) * recipe.dot_scale)
                        .clamp(0.30, 1.02);
                    push_palette(&mut palette, &painting);
                    paintings_map.insert(paint_key.clone(), painting);
                    entities_map.insert(
                        clean_id.clone(),
                        json!({
                            "id": clean_id,
                            "label": layer_label,
                            "brush": brush,
                            "forms": {
                                "main": { "painting": paint_key, "swing": swing },
                                "still": { "painting": paint_key }
                            }
                        }),
                    );
                    living_holds.insert(
                        clean_id.clone(),
                        actors::book_actor_hold("main", [0.0, 0.0], size, depth, idx as i32, travel),
                    );
                    calm_holds.insert(
                        clean_id.clone(),
                        actors::book_actor_hold("still", [0.0, 0.0], size, depth, idx as i32, None),
                    );
                    let component = format!("Actor{}", to_pascal_case(&clean_id));
                    pc_component_defs.push_str(&actors::pc_actor_component(
                        &component, &paint_key, None, &swing, "",
                    ));
                    pc_living_holds.push_str(&actors::pc_actor_hold(
                        &component, &clean_id, [0.0, 0.0], web_size, depth, travel, false,
                    ));
                    pc_calm_holds.push_str(&actors::pc_actor_hold(
                        &component, &clean_id, [0.0, 0.0], web_size, depth, None, true,
                    ));
                    manifest_layers.push(json!({
                        "id": clean_id,
                        "label": layer_label.replace('"', "'"),
                        "role": declared_role,
                        "depth": depth,
                        "renderMode": "particles",
                        "rig": kind,
                        "url": asset_rel,
                    }));
                    rigged_actors.push(clean_id);
                    continue;
                }
            }
            // Scenery (or an actor the rig declined): crisp full-res parallax plane.
            let role = actors::scenery_motion_role(declared_role);
            let is_drifting_sky = role == "clouds" || (role == "sky" && n_layers >= 3);
            let t = if n_layers <= 1 {
                0.5
            } else {
                idx as f32 / (n_layers - 1) as f32
            };
            let (bp_depth, px, py) = if role == "light" {
                if let Some((parent_id, parent_depth, ppx, ppy)) = &last_mid_parallax {
                    attached_lights.push((parent_id.clone(), clean_id.clone()));
                    ((parent_depth - 0.005).clamp(-0.08, 0.88), *ppx, *ppy)
                } else {
                    let d = (0.86 - t * 0.90).clamp(-0.08, 0.90);
                    let x = ((0.004 + t * 0.044) * depth_mul).clamp(0.004, 0.056);
                    let y = ((0.001 + t * 0.006) * depth_mul).clamp(0.001, 0.010);
                    (d, x, y)
                }
            } else {
                let d = match role {
                    "sky_base" => 0.90,
                    "clouds" => 0.82,
                    "sky" => 0.84,
                    "far" => 0.66,
                    "mid" => 0.48,
                    "near" => 0.36,
                    "foliage" => 0.28,
                    "subject" => 0.14,
                    "foreground" => -0.02,
                    _ => (0.82 - t * 0.86).clamp(-0.08, 0.88),
                };
                let base_px = match role {
                    "sky_base" => 0.0035,
                    "clouds" => 0.0075,
                    "sky" => 0.0060,
                    "far" => 0.0130,
                    "mid" => 0.0210,
                    "near" => 0.0300,
                    "foliage" => 0.0340,
                    "subject" => 0.0420,
                    "foreground" => 0.0500,
                    _ => 0.006 + t * 0.042,
                };
                let base_py = match role {
                    "sky_base" => 0.0010,
                    "clouds" => 0.0018,
                    "far" => 0.0028,
                    "mid" => 0.0042,
                    "near" => 0.0055,
                    "foliage" => 0.0060,
                    "subject" => 0.0075,
                    "foreground" => 0.0090,
                    _ => 0.0015 + t * 0.0065,
                };
                let x = (base_px * depth_mul).clamp(0.003, 0.058);
                let y = (base_py * depth_mul).clamp(0.001, 0.011);
                if role == "mid" {
                    last_mid_parallax = Some((clean_id.clone(), d, x, y));
                }
                (d, x, y)
            };
            // Positive `drift_x` shifts sampled UVs negatively -> clouds visibly glide LEFT -> RIGHT!
            let drift_x = if role == "clouds" {
                (0.022 * wind_scale).clamp(0.012, 0.040)
            } else if role == "sky" && n_layers >= 3 {
                (0.010 * wind_scale).clamp(0.005, 0.022)
            } else {
                0.0
            };
            // Smooth cozy hearthlight pulse `[minOpacity, maxOpacity, periodSeconds]` for window lights
            let pulse: Option<[f32; 3]> = if role == "light" {
                Some([0.0, 1.0, 6.2])
            } else {
                None
            };
            // Physically grounded bottom-anchored wind sway: `[amplitude, frequency, anchorY]`.
            let (top_y, bottom_y) = match role {
                "foliage" | "subject" | "foreground" => measure_layer_vertical_span(layer_bytes),
                _ => (0.0, 1.0),
            };
            let span_h = (bottom_y - top_y).clamp(0.18, 1.0);
            let sway: [f32; 3] = match role {
                "foliage" => [
                    (0.015 * wind_scale).clamp(0.007, 0.026),
                    1.35 * wind_scale.sqrt(),
                    bottom_y.clamp(0.40, 0.98),
                ],
                "subject" => [
                    (0.0065 * wind_scale).clamp(0.003, 0.012),
                    1.60 * wind_scale.sqrt(),
                    bottom_y.clamp(0.55, 0.98),
                ],
                "foreground" => {
                    let fg_amp = (0.016 * (1.0 / span_h).clamp(1.0, 4.8) * wind_scale)
                        .clamp(0.018, 0.095);
                    [fg_amp, 1.85 * wind_scale.sqrt(), bottom_y.clamp(0.85, 1.0)]
                }
                _ => [0.0, 0.0, 1.0],
            };

            // Keep offline Metal brushstroke paintings populated in `book.json` for iOS/macOS bundle parity
            if let Ok(painted_val) =
                crate::ingest::image_to_layer_painting(layer_bytes, &paint_key, layer_budget)
            {
                push_palette(&mut palette, &painted_val);
                paintings_map.insert(paint_key.clone(), painted_val);
                entities_map.insert(
                    clean_id.clone(),
                    json!({
                        "id": clean_id,
                        "label": layer_label,
                        "brush": (actors::layer_brush_factor(role) * recipe.dot_scale).clamp(0.30, 1.2),
                        "forms": {
                            "main": { "painting": paint_key },
                            "still": { "painting": paint_key }
                        }
                    }),
                );
                living_holds.insert(
                    clean_id.clone(),
                    json!({ "as": "main", "at": [0.0, 0.0], "depth": bp_depth, "order": idx as i32, "size": 1.12, "alpha": 1.0 }),
                );
                calm_holds.insert(
                    clean_id.clone(),
                    json!({ "as": "still", "at": [0.0, 0.0], "depth": bp_depth, "order": idx as i32, "size": 1.12, "alpha": 1.0 }),
                );
            }

            let safe_label = layer_label.replace('"', "'");
            let bp_size = 1.12;
            let mut bp_obj = json!({
                "id": clean_id,
                "label": safe_label,
                "role": role,
                "imageUrl": asset_rel,
                "depth": bp_depth,
                "size": bp_size,
                "parallax": [px, py],
                "parallaxDuration": parallax_dur,
                "drift": [drift_x, 0.0],
                "sway": sway,
                "wrap": is_drifting_sky && drift_x > 0.0,
                "opacity": 1.0,
                "visible": true,
            });
            if let Some(p) = pulse {
                bp_obj["pulse"] = json!(p);
            }
            backplates_vec.push(bp_obj);
            let drift_clause = if drift_x > 0.0 {
                format!(", drift: [{drift_x:.4}, 0], wrap: true")
            } else {
                String::new()
            };
            let sway_clause = if sway[0] > 0.0001 {
                format!(", sway: [{:.4}, {:.2}, {:.2}]", sway[0], sway[1], sway[2])
            } else {
                String::new()
            };
            let pulse_clause = if let Some(p) = pulse {
                format!(", pulse: [{:.2}, {:.2}, {:.2}]", p[0], p[1], p[2])
            } else {
                String::new()
            };
            pc_backplate_lines.push_str(&format!(
                "    Backplate {clean_id}(id: \"{clean_id}\", label: \"{safe_label}\", role: \"{role}\", imageUrl: \"{asset_rel}\", depth: {bp_depth:.3}, size: {bp_size:.2}, parallax: [{px:.4}, {py:.4}], parallaxDuration: {parallax_dur:.2}{drift_clause}{sway_clause}{pulse_clause})\n"
            ));
            manifest_layers.push(json!({
                "id": clean_id,
                "label": safe_label,
                "role": role,
                "depth": bp_depth,
                "renderMode": "plane",
                "url": asset_rel,
            }));
        }
        tag_attached_light_edit_groups(
            &attached_lights,
            [&mut living_holds, &mut calm_holds],
            &mut manifest_layers,
        );

        // Delicate golden pollen motes on the breeze — a living particle actor in BOTH the
        // Paperclip source and the native book (iOS/macOS parity).
        let breeze_paint = build_ambient_breeze_painting(&palette);
        paintings_map.insert("ambient_breeze_paint".to_string(), breeze_paint);
        let pollen_flow = json!({ "kind": "wave", "duration": 9.0, "far": 0.018, "waves": 1.0 });
        entities_map.insert(
            "sunlit_pollen".to_string(),
            json!({
                "id": "sunlit_pollen",
                "label": "Sunlit Pollen",
                "brush": 0.5,
                "forms": {
                    "main": { "painting": "ambient_breeze_paint", "flows": [pollen_flow] },
                    "still": { "painting": "ambient_breeze_paint" }
                }
            }),
        );
        let pollen_order = n_layers as i32 + 1;
        living_holds.insert(
            "sunlit_pollen".to_string(),
            actors::book_actor_hold("main", [0.0, 0.0], 1.08, -0.10, pollen_order, None),
        );
        calm_holds.insert(
            "sunlit_pollen".to_string(),
            actors::book_actor_hold("still", [0.0, 0.0], 1.08, -0.10, pollen_order, None),
        );
        pc_component_defs.push_str(
            "public component SunlitPollen {\n  render Entity(kind: \"painting\", painting: \"ambient_breeze_paint\", dots: 20) {\n    Flow(kind: \"wave\", duration: 9.0, far: 0.018, waves: 1.0)\n  }\n}\n\n",
        );
        pc_living_holds.push_str("      SunlitPollen sunlit_pollen(at: [0, 0], size: 1.08, depth: -0.10)\n");
        pc_calm_holds.push_str(
            "      SunlitPollen sunlit_pollen(at: [0, 0], size: 1.08, depth: -0.10, still: true)\n",
        );

        // Legacy meadow demo: fluttering painted butterflies over the wildflowers, flapped by the
        // SAME shared wing rig as peeled butterfly actors and present in the native book too.
        let legacy_meadow = !is_planned_scene
            && actors::wants_meadow_butterflies(layers.iter().map(|(id, label, ..)| (*id, *label)));
        if legacy_meadow {
            for (bf_idx, bf) in MEADOW_BUTTERFLIES.iter().enumerate() {
                let mut painting =
                    build_butterfly_painting(bf.paint_key, bf.colors[0], bf.colors[1], bf.colors[2]);
                let mut swing = rig::rig_painting("butterfly", &mut painting, wind_scale)
                    .map(actors::normalize_swing)
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| actors::legacy_wing_swing(bf.legacy_angle, bf.legacy_duration));
                actors::offset_swing_phase(&mut swing, bf_idx as f64 * 0.33);
                let flow = json!({ "kind": "wave", "duration": bf.wave[0], "far": bf.wave[1], "waves": bf.wave[2] });
                paintings_map.insert(bf.paint_key.to_string(), painting);
                entities_map.insert(
                    bf.instance.to_string(),
                    json!({
                        "id": bf.instance,
                        "label": bf.component,
                        "brush": (0.58 * recipe.dot_scale).clamp(0.32, 1.0),
                        "forms": {
                            "main": { "painting": bf.paint_key, "swing": swing, "flows": [flow] },
                            "still": { "painting": bf.paint_key }
                        }
                    }),
                );
                let order = pollen_order + 1 + bf_idx as i32;
                let travel = Some((bf.travel, bf.travel_duration));
                living_holds.insert(
                    bf.instance.to_string(),
                    actors::book_actor_hold("main", bf.at, bf.size, bf.depth, order, travel),
                );
                let flow_line = format!(
                    "    Flow(kind: \"wave\", duration: {}, far: {}, waves: {})\n",
                    bf.wave[0], bf.wave[1], bf.wave[2]
                );
                pc_component_defs.push_str(&actors::pc_actor_component(
                    bf.component,
                    bf.paint_key,
                    Some(bf.dots),
                    &swing,
                    &flow_line,
                ));
                pc_living_holds.push_str(&actors::pc_actor_hold(
                    bf.component, bf.instance, bf.at, bf.size, bf.depth, travel, false,
                ));
                if let Some((calm_at, calm_size)) = bf.calm {
                    calm_holds.insert(
                        bf.instance.to_string(),
                        actors::book_actor_hold("still", calm_at, calm_size, bf.depth, order, None),
                    );
                    pc_calm_holds.push_str(&actors::pc_actor_hold(
                        bf.component, bf.instance, calm_at, calm_size, bf.depth, None, true,
                    ));
                }
                rigged_actors.push(bf.instance.to_string());
            }
        }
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
            push_palette(&mut palette, &env_val);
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

        push_palette(&mut palette, &decomp.subject_painting);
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
        push_palette(&mut palette, &painted_val);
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

    Ok(BrushworkBuild {
        book_json,
        gpu_bundle: gpu_bundle_bytes,
        pc_files,
        rigged_actors,
    })
}

/// Tag each attached light and its parent root with the root's sanitized id as `editGroup` (the
/// standalone book editor's stable group key) on every given scene's holds and on the matching
/// `layeredManifest` layers. Membership is exactly the light → mid parallax pairing; a pair missing
/// a hold in any scene is skipped so no group link dangles. Metadata only: rendering ignores it.
fn tag_attached_light_edit_groups(
    pairs: &[(String, String)],
    mut scene_holds: [&mut Map<String, Value>; 2],
    manifest_layers: &mut [Value],
) {
    for (root, light) in pairs {
        let complete = scene_holds
            .iter()
            .all(|holds| holds.contains_key(root) && holds.contains_key(light));
        if !complete {
            continue;
        }
        let group = Value::String(root.clone());
        for holds in scene_holds.iter_mut() {
            for id in [root, light] {
                if let Some(hold) = holds.get_mut(id).and_then(Value::as_object_mut) {
                    hold.insert("editGroup".to_string(), group.clone());
                }
            }
        }
        for layer in manifest_layers.iter_mut() {
            let member = layer
                .get("id")
                .and_then(Value::as_str)
                .is_some_and(|id| id == root || id == light);
            if let Some(entry) = layer.as_object_mut().filter(|_| member) {
                entry.insert("editGroup".to_string(), group.clone());
            }
        }
    }
}

/// Compiled outputs of [`build_brushwork_book_and_bundle`].
struct BrushworkBuild {
    book_json: Vec<u8>,
    gpu_bundle: Vec<u8>,
    pc_files: BTreeMap<String, String>,
    /// Entity ids rendered as rigged living actors (peeled actors + shared-rig meadow butterflies).
    rigged_actors: Vec<String>,
}

/// Paint an actor layer with dense deterministic strokes and rig it. `None` when the layer has no
/// visible strokes or the rig declines it (the caller then keeps the layer as a plane).
fn rig_layer_actor(
    kind: &str,
    layer_bytes: &[u8],
    paint_key: &str,
    dot_budget: usize,
    wind_scale: f32,
) -> Option<(Value, Vec<Value>)> {
    let mut painting =
        crate::ingest::image_to_layer_painting(layer_bytes, paint_key, dot_budget).ok()?;
    let swing = actors::normalize_swing(rig::rig_painting(kind, &mut painting, wind_scale)?);
    if swing.is_empty() {
        return None;
    }
    Some((painting, swing))
}

/// Decorative meadow butterfly preserved from the legacy multiplane demo.
struct MeadowButterfly {
    component: &'static str,
    instance: &'static str,
    paint_key: &'static str,
    colors: [&'static str; 3],
    dots: usize,
    legacy_angle: f64,
    legacy_duration: f64,
    /// `[duration, far, waves]` of the gentle wave drift.
    wave: [f64; 3],
    at: [f32; 2],
    size: f32,
    depth: f32,
    travel: [f32; 2],
    travel_duration: f32,
    calm: Option<([f32; 2], f32)>,
}

const MEADOW_BUTTERFLIES: &[MeadowButterfly] = &[
    MeadowButterfly {
        component: "SwallowtailButterfly",
        instance: "butterfly_gold",
        paint_key: "swallowtail_butterfly_paint",
        colors: ["#f4b942", "#fff0a8", "#e87828"],
        dots: 96,
        legacy_angle: 64.0,
        legacy_duration: 0.34,
        wave: [4.2, 0.032, 1.5],
        at: [-0.26, 0.24],
        size: 0.068,
        depth: 0.06,
        travel: [0.42, -0.18],
        travel_duration: 11.0,
        calm: Some(([-0.18, 0.22], 0.062)),
    },
    MeadowButterfly {
        component: "CreamButterfly",
        instance: "butterfly_cream",
        paint_key: "cream_butterfly_paint",
        colors: ["#fff6d6", "#ffffff", "#f2cf7e"],
        dots: 84,
        legacy_angle: 62.0,
        legacy_duration: 0.38,
        wave: [5.0, 0.036, 1.2],
        at: [0.16, 0.28],
        size: 0.056,
        depth: 0.12,
        travel: [-0.34, -0.14],
        travel_duration: 13.5,
        calm: None,
    },
    MeadowButterfly {
        component: "BlueButterfly",
        instance: "butterfly_blue",
        paint_key: "blue_butterfly_paint",
        colors: ["#6db6e8", "#c8ecff", "#3b7fb8"],
        dots: 80,
        legacy_angle: 66.0,
        legacy_duration: 0.30,
        wave: [3.8, 0.030, 1.8],
        at: [-0.04, 0.16],
        size: 0.050,
        depth: 0.20,
        travel: [0.30, -0.10],
        travel_duration: 9.5,
        calm: None,
    },
];

/// Outcome of the slicing stage (Hero peel → blind vision → nothing).
struct SliceOutcome {
    layers: Vec<(String, String, Vec<u8>, f32, f32)>,
    single_cutout: Option<Vec<u8>>,
    peeled: bool,
    cancelled: bool,
}

/// Time left for the peel stage inside the run deadline, keeping a reserve for compile & emit.
/// `None` = no deadline configured.
fn peel_window(budget: ExecutionBudget, started: Instant) -> Option<Duration> {
    if budget.deadline_ms == 0 {
        return None;
    }
    let deadline = Duration::from_millis(budget.deadline_ms);
    let reserve = (deadline / 5).min(Duration::from_secs(20));
    Some(deadline.saturating_sub(started.elapsed()).saturating_sub(reserve))
}

/// Per-slot peel concurrency so `N` concurrent slots never exceed the run's `max_concurrency`.
fn per_slot_peel_concurrency(budget: ExecutionBudget, concurrent_slots: usize) -> usize {
    let total = budget.max_concurrency.max(1);
    (total / concurrent_slots.clamp(1, total)).max(1)
}

fn layered_from_vision(layers: Vec<crate::vision::VisionLayerOutput>) -> Vec<(String, String, Vec<u8>, f32, f32)> {
    let n = layers.len();
    layers
        .into_iter()
        .enumerate()
        .map(|(idx, layer)| {
            let z = -0.35 + (idx as f32 / (n.saturating_sub(1).max(1)) as f32) * 0.78;
            let sway = if idx == 0 { 0.0 } else { 0.45 + idx as f32 * 0.22 };
            (layer.id, layer.label, layer.bytes, z, sway)
        })
        .collect()
}

/// Await a host future unless the run is cancelled first (`None` = cancelled).
async fn unless_cancelled<T>(
    host: &dyn HostCapabilities,
    fut: impl std::future::Future<Output = T>,
) -> Option<T> {
    let cancel = host.cancellation();
    if cancel.is_cancelled() {
        return None;
    }
    tokio::select! {
        biased;
        _ = cancel.cancelled() => None,
        out = fut => Some(out),
    }
}

/// Hero-guided peel first (exact `<role>_<n>` layers), then the blind vision fallback
/// (`Decompose` → multi-layer or cutout, else `Cutout`). Never horizontal strip cuts.
async fn peel_or_slice(
    host: &dyn HostCapabilities,
    ill_bytes: &[u8],
    max_concurrency: usize,
    window: Option<Duration>,
) -> SliceOutcome {
    let mut out = SliceOutcome {
        layers: Vec::new(),
        single_cutout: None,
        peeled: false,
        cancelled: false,
    };
    let peel = async {
        match window {
            Some(w) if w.is_zero() => Err("no time left in the run budget to peel".to_string()),
            Some(w) => tokio::time::timeout(w, host.peel_hero(ill_bytes, max_concurrency.max(1)))
                .await
                .unwrap_or_else(|_| Err("hero peel exceeded the run budget".to_string())),
            None => host.peel_hero(ill_bytes, max_concurrency.max(1)).await,
        }
    };
    let Some(peeled) = unless_cancelled(host, peel).await else {
        out.cancelled = true;
        return out;
    };
    if let Ok(vres) = peeled {
        if vres.layers.len() >= 2 {
            out.layers = layered_from_vision(vres.layers);
            out.peeled = true;
            return out;
        }
    }

    let vg = host.vision_guarantees();
    let op = if vg.layer_decomposition {
        VisionOp::Decompose
    } else if vg.subject_cutout {
        VisionOp::Cutout
    } else {
        return out;
    };
    let Some(blind) = unless_cancelled(host, host.run_vision(op, ill_bytes)).await else {
        out.cancelled = true;
        return out;
    };
    if let Ok(vres) = blind {
        if op == VisionOp::Decompose && vres.layers.len() >= 2 {
            out.layers = layered_from_vision(vres.layers);
        } else if let Some(cutout) = vres.cutout_png {
            out.single_cutout = Some(cutout);
        }
    }
    out
}

/// Persist sliced layers as immutable checkpoint artifacts so downstream locks / continues reuse
/// the exact digests. A lone cutout persists as backdrop + subject.
fn persist_slice_layers(
    host: &dyn HostCapabilities,
    ill_bytes: &[u8],
    slice: &SliceOutcome,
) -> Result<Vec<BrushworkLayerRef>, String> {
    let mut refs = Vec::with_capacity(slice.layers.len().max(2));
    for (lid, llabel, lbytes, z, sway) in &slice.layers {
        let lref = host.write_artifact(
            lbytes,
            &format!("{lid}.png"),
            "image/png",
            ArtifactRole::Checkpoint,
            "image.layer.v1",
            1,
            vec![],
        )?;
        refs.push(BrushworkLayerRef {
            id: lid.clone(),
            label: llabel.clone(),
            digest: lref.digest,
            depth_z: *z,
            sway: *sway,
        });
    }
    if refs.is_empty() {
        if let Some(ref cut) = slice.single_cutout {
            let bg_ref = host.write_artifact(
                ill_bytes,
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
            refs.push(BrushworkLayerRef {
                id: "layer-backdrop".to_string(),
                label: "Atmosphere Backdrop".to_string(),
                digest: bg_ref.digest,
                depth_z: -0.35,
                sway: 0.0,
            });
            refs.push(BrushworkLayerRef {
                id: "layer-subject".to_string(),
                label: "Lifted Subject".to_string(),
                digest: cut_ref.digest,
                depth_z: 0.35,
                sway: 0.9,
            });
        }
    }
    Ok(refs)
}

/// Resolve every immutable layer of an already-sliced checkpoint (`None` if any is missing).
fn resolve_checkpoint_layers(
    host: &dyn HostCapabilities,
    refs: &[BrushworkLayerRef],
) -> Option<Vec<(String, String, Vec<u8>, f32, f32)>> {
    if refs.is_empty() {
        return None;
    }
    refs.iter()
        .map(|lr| {
            host.read_artifact(&lr.digest)
                .ok()
                .map(|(_, bytes)| (lr.id.clone(), lr.label.clone(), bytes, lr.depth_z, lr.sway))
        })
        .collect()
}

/// Live control overrides shared by every compile.
#[derive(Debug, Clone)]
struct BuildKnobs {
    wind: f32,
    density: f32,
    depth: f32,
    look_override: Option<String>,
    paper: Option<f32>,
    bristles: Option<f32>,
}

/// Compile a sliced (multiplane / actor) book off the async runtime.
async fn compile_sliced(
    title: String,
    recipe: &'static CraftRecipe,
    ill_bytes: Vec<u8>,
    layers: Vec<(String, String, Vec<u8>, f32, f32)>,
    single_cutout: Option<Vec<u8>>,
    knobs: BuildKnobs,
) -> Result<BrushworkBuild, String> {
    tokio::task::spawn_blocking(move || {
        let layer_slices: Vec<(&str, &str, &[u8], f32, f32)> = layers
            .iter()
            .map(|(id, lbl, b, z, s)| (id.as_str(), lbl.as_str(), b.as_slice(), *z, *s))
            .collect();
        build_brushwork_book_and_bundle(
            &title,
            recipe,
            &ill_bytes,
            &layer_slices,
            single_cutout.as_deref(),
            true,
            knobs.wind,
            knobs.density,
            knobs.depth,
            knobs.look_override.as_deref(),
            knobs.paper,
            knobs.bristles,
        )
    })
    .await
    .map_err(|e| format!("brushwork slice compile join: {e}"))?
}

fn layer_asset_digests(refs: &[BrushworkLayerRef], into: &mut BTreeMap<String, String>) {
    for lr in refs {
        into.insert(format!("layers/{}.png", sanitize_pc_ident(&lr.id)), lr.digest.clone());
    }
}

/// Autonomous `Generate` + `fidelity: Full` slot: illustration → Hero peel (→ blind fallback) →
/// rigged living playable, emitted as a `Ready` r1 with both stage checkpoints.
#[allow(clippy::too_many_arguments)]
async fn run_full_fidelity_slot(
    host: &dyn HostCapabilities,
    slot: usize,
    recipe: &'static CraftRecipe,
    interpretation: String,
    study_png: Vec<u8>,
    study_ref: ArtifactRef,
    nonce: String,
    base_ref: Option<CandidateRef>,
    knobs: BuildKnobs,
    peel_concurrency: usize,
    started: Instant,
) {
    let fail = |code: &str, message: String| {
        host.emit(EngineEvent::Failed {
            slot,
            code: code.to_string(),
            message,
            retryable: true,
        });
    };
    host.emit(EngineEvent::Progress {
        slot: Some(slot),
        label: "Peeling living layers…".to_string(),
        detail: Some("Separating sky, scenery, and actors for rigging".to_string()),
        fraction: Some(0.55),
    });
    let slice = peel_or_slice(host, &study_png, peel_concurrency, peel_window(host.budget(), started)).await;
    if slice.cancelled || host.cancellation().is_cancelled() {
        return;
    }
    let stored_layers = match persist_slice_layers(host, &study_png, &slice) {
        Ok(v) => v,
        Err(e) => return fail("artifact_write_failed", e),
    };
    host.emit(EngineEvent::Progress {
        slot: Some(slot),
        label: "Rigging living actors…".to_string(),
        detail: Some(if slice.peeled {
            format!("{} peeled layers", stored_layers.len())
        } else {
            "Blind layer fallback".to_string()
        }),
        fraction: Some(0.8),
    });

    let palette = image::load_from_memory(&study_png)
        .ok()
        .map(|img| extract_palette_from_image(&img, 6))
        .unwrap_or_else(|| vec![recipe.bg_hex.to_string()]);
    let look_preset = knobs
        .look_override
        .as_deref()
        .filter(|s| !s.is_empty() && *s != "auto")
        .unwrap_or(recipe.look_preset)
        .to_string();
    let build = match compile_sliced(
        interpretation.clone(),
        recipe,
        study_png.clone(),
        slice.layers,
        slice.single_cutout,
        knobs,
    )
    .await
    {
        Ok(b) => b,
        Err(e) => return fail("brushwork_compile_failed", e),
    };
    if host.cancellation().is_cancelled() {
        return;
    }

    let write = |bytes: &[u8], name: String, media: &str, role: ArtifactRole, format: &str, requires: Vec<String>| {
        host.write_artifact(bytes, &name, media, role, format, 1, requires)
    };
    let book_ref = match write(&build.book_json, format!("book-{slot}.json"), "application/json", ArtifactRole::Source, "dotwork.book.v1", vec![]) {
        Ok(r) => r,
        Err(e) => return fail("artifact_write_failed", e),
    };
    let bundle_ref = match write(
        &build.gpu_bundle,
        format!("brushwork-living-{slot}.dotwork"),
        "application/zip",
        ArtifactRole::Playable,
        OUTPUT_PROFILE_BRUSHWORK_GPU,
        vec!["brushwork-gpu".to_string()],
    ) {
        Ok(r) => r,
        Err(e) => return fail("artifact_write_failed", e),
    };
    let ill_payload = BrushworkCheckpointPayload {
        kind: "illustration".to_string(),
        interpretation: interpretation.clone(),
        illustration_digest: study_ref.digest.clone(),
        medium: recipe.medium.to_string(),
        look_preset: Some(look_preset),
        palette,
        layers: vec![],
    };
    let sliced_payload = BrushworkCheckpointPayload {
        kind: "sliced".to_string(),
        layers: stored_layers.clone(),
        ..ill_payload.clone()
    };
    let ill_ckpt = match write(
        &serde_json::to_vec(&ill_payload).unwrap_or_default(),
        format!("ckpt-ill-{slot}.json"),
        "application/json",
        ArtifactRole::Checkpoint,
        "dotwork.brushwork.checkpoint.v1",
        vec![],
    ) {
        Ok(r) => r,
        Err(e) => return fail("artifact_write_failed", e),
    };
    let sliced_ckpt = match write(
        &serde_json::to_vec(&sliced_payload).unwrap_or_default(),
        format!("ckpt-sliced-{slot}.json"),
        "application/json",
        ArtifactRole::Checkpoint,
        "dotwork.brushwork.checkpoint.v1",
        vec![],
    ) {
        Ok(r) => r,
        Err(e) => return fail("artifact_write_failed", e),
    };

    let mut asset_digests = BTreeMap::new();
    asset_digests.insert("book.json".to_string(), book_ref.digest.clone());
    asset_digests.insert("brushwork.dotwork".to_string(), bundle_ref.digest.clone());
    asset_digests.insert("study.png".to_string(), study_ref.digest.clone());
    layer_asset_digests(&stored_layers, &mut asset_digests);

    let n_layers = stored_layers.len();
    let n_actors = build.rigged_actors.len();
    host.emit(EngineEvent::Candidate {
        slot,
        candidate: Candidate {
            id: format!("bw-{nonce}-s{slot}"),
            revision: 1,
            target_id: "dotwork/brushwork".to_string(),
            label: format!("{} · {} ({} layers, {} living actors)", slot + 1, recipe.name, n_layers, n_actors),
            readiness: CandidateReadiness::Ready,
            artifacts: vec![study_ref, bundle_ref],
            checkpoints: vec![
                CheckpointOffer {
                    checkpoint_ref: format!("ckpt:bw:{}", ill_ckpt.digest),
                    label: "Keep illustration".to_string(),
                    description: Some("Freeze the painted artwork and vary brushwork filters & motion".to_string()),
                },
                CheckpointOffer {
                    checkpoint_ref: format!("ckpt:bw:{}", sliced_ckpt.digest),
                    label: "Keep illustration & depth".to_string(),
                    description: Some("Freeze all peeled layers & actors and vary motion & pigment feel".to_string()),
                },
            ],
            controls: BrushworkCreativeEngine::default_controls(),
            continuation: format!("ckpt:bw:{}", sliced_ckpt.digest),
            draft_take_ref: None,
            parent_candidate_id: base_ref.as_ref().map(|b| b.candidate_id.clone()),
            parent_revision: base_ref.as_ref().map(|b| b.revision),
            locked_checkpoint: None,
        },
        doc_patch: Some(CandidateDocPatch {
            pc_files: build.pc_files,
            extra_text_files: BTreeMap::new(),
            asset_digests,
            active_pc_path: Some("brushwork.pc".to_string()),
            active_target: Some("dotwork/brushwork".to_string()),
            engine: Some("brushwork".to_string()),
            summary: Some(format!(
                "Brushwork {} ({interpretation}) · {n_layers} layers, {n_actors} living actors",
                recipe.name
            )),
        }),
    });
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
            let started = Instant::now();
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

                // Reuse: an already-sliced base keeps its immutable layer digests (no re-peel).
                let reused_layers = if payload.kind == "sliced" {
                    resolve_checkpoint_layers(host, &payload.layers)
                } else {
                    None
                };
                let (raw_layers, single_cutout, stored_layer_refs) = if let Some(layers) = reused_layers {
                    host.emit(EngineEvent::Progress {
                        slot: Some(0),
                        label: "Reusing peeled layers…".to_string(),
                        detail: Some("Keeping the exact sliced layers and re-rigging living actors".to_string()),
                        fraction: Some(0.35),
                    });
                    (layers, None, payload.layers.clone())
                } else {
                    host.emit(EngineEvent::Progress {
                        slot: Some(0),
                        label: "Peeling depth layers…".to_string(),
                        detail: Some("Separating sky, scenery, and living actors for parallax & rigging".to_string()),
                        fraction: Some(0.35),
                    });
                    // Stage 2: Hero-guided peel first, then blind semantic slicing (zero vendor/OS
                    // names in engine; host routes to its layered / cutout services). Never strip cuts!
                    let slice = peel_or_slice(
                        host,
                        &ill_bytes,
                        host.budget().max_concurrency,
                        peel_window(host.budget(), started),
                    )
                    .await;
                    if slice.cancelled || cancel.is_cancelled() {
                        return Ok(());
                    }
                    // Persist each sliced semantic layer so downstream locks reuse exact digests.
                    let refs = persist_slice_layers(host, &ill_bytes, &slice)?;
                    (slice.layers, slice.single_cutout, refs)
                };
                if cancel.is_cancelled() {
                    return Ok(());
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

                let BrushworkBuild {
                    book_json,
                    gpu_bundle,
                    pc_files,
                    rigged_actors,
                } = compile_sliced(
                    payload.interpretation.clone(),
                    recipe,
                    ill_bytes.clone(),
                    raw_layers,
                    single_cutout,
                    BuildKnobs {
                        wind: wind_ctrl,
                        density: density_ctrl,
                        depth: depth_ctrl,
                        look_override: active_look_override,
                        paper: paper_ctrl,
                        bristles: bristles_ctrl,
                    },
                )
                .await?;
                if cancel.is_cancelled() {
                    return Ok(());
                }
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
                            format!("{} living actors animated", rigged_actors.len()),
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

                        let BrushworkBuild {
                            book_json,
                            gpu_bundle,
                            pc_files,
                            ..
                        } = match compiled {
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
            let reference_pull = req.steering.reference_pull;
            let mut sketch_response: Option<Value> = None;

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
                let mut prompt = format!(
                    "Look at this rough sketch/seed and propose {count} VISIBLY DISTINCT painterly illustration directions (drift={drift:.2}).\n\
                     User note: {note}{taste_clause}{history_clause}\n\
                     Return strict JSON: {{\"interpretation\": \"short 3-6 word description of what was drawn\", \"prompts\": [\"full painting prompt 1\", ...]}}",
                    count = req.count,
                    note = user_text.unwrap_or("(none — infer purely from sketch)"),
                );
                if seed_img_bytes.is_some() {
                    prompt.push_str(&sketch::interpretation_instructions(reference_pull));
                }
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
                    sketch_response = Some(v);
                }
            }

            let sketch_guidance = seed_img_bytes
                .as_ref()
                .map(|_| sketch::SketchGuidance::decide(sketch_response.as_ref(), reference_pull));
            let mut summary = format!(
                "Painting {} distinct interpretations of \"{}\".",
                req.count, interpretation
            );
            if let Some(guidance) = &sketch_guidance {
                summary.push(' ');
                summary.push_str(&guidance.summary_note());
            }

            host.emit(EngineEvent::Reflection {
                summary,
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
            let budget = host.budget();
            let sem = Arc::new(Semaphore::new(budget.max_concurrency.max(1)));
            let peel_concurrency = per_slot_peel_concurrency(budget, slots.len());
            let full_fidelity = req.fidelity == ExploreFidelity::Full;
            let mut futs = Vec::with_capacity(slots.len());

            for slot in slots {
                let sem = Arc::clone(&sem);
                let cancel = cancel.clone();
                let recipe = select_recipe(slot, &req.nonce, medium_pref, drift);
                let interp = interpretation.clone();
                let custom_prompt = slot_prompts.get(slot).cloned();
                let sketch_guidance = sketch_guidance.clone();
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

                    let prompt = sketch::slot_prompt(
                        custom_prompt,
                        &interp,
                        recipe.prompt_clause,
                        sketch_guidance.as_ref(),
                    );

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

                    // Autonomous doodle-to-playable: peel + rig this illustration in the same request.
                    if full_fidelity {
                        run_full_fidelity_slot(
                            host,
                            slot,
                            recipe,
                            interp,
                            study_png,
                            study_ref,
                            nonce,
                            base_ref,
                            BuildKnobs {
                                wind: wind_ctrl,
                                density: density_ctrl,
                                depth: depth_ctrl,
                                look_override: look_override_slot,
                                paper: paper_ctrl,
                                bristles: bristles_ctrl,
                            },
                            peel_concurrency,
                            started,
                        )
                        .await;
                        return;
                    }

                    // Cheap Preview: single painted plane, zero vision calls.
                    let interp_c = interp.clone();
                    let study_png_c = study_png.clone();
                    let look_override_c = look_override_slot.clone();
                    let compile_res = tokio::task::spawn_blocking(move || {
                        let palette = image::load_from_memory(&study_png_c)
                            .ok()
                            .map(|img| extract_palette_from_image(&img, 6))
                            .unwrap_or_else(|| vec![recipe.bg_hex.to_string()]);
                        let BrushworkBuild {
                            book_json,
                            gpu_bundle,
                            pc_files,
                            ..
                        } = build_brushwork_book_and_bundle(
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
