//! Hero-guided multiplane scene planning + parallel chroma peeling.
//!
//! Given ONE finished painting (the Hero), a strict, bounded Vision-LLM "director"
//! ([`DesignerProvider::vision_json`]) plans the back-to-front multiplane layers, then every layer
//! is produced by a reference-conditioned raster edit of the SAME Hero
//! ([`DesignerProvider::edit_image`]), run with bounded concurrency while preserving plan order:
//!
//! - layer 0 (`sky_base`) is a full-frame fully opaque base plate with every peeled element removed
//!   and the content they obscured reconstructed;
//! - every other layer isolates one element on flat `#FF00FF`, reconstructing its hidden parts,
//!   and is converted to RGBA by the shared Rust [`chroma_key_magenta_to_rgba`] despill primitive.
//!
//! All outputs are validated (decodable raster, dimensions/aspect, opacity of the base, key
//! coverage of peeled layers, labels). Any failure fails the whole peel: no partial results.

use std::time::Duration;

use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine as _;
use futures_util::stream::{self, StreamExt};
use serde::Deserialize;
use serde_json::Value;

use crate::designer::VisionImageInput;
use crate::exploration::protocol::HostCapabilities;
use crate::vision::{chroma_key_magenta_to_rgba, VisionLayerOutput, VisionResult};

/// Provider label stamped on Hero-peel [`VisionResult`]s.
pub const HERO_PEEL_PROVIDER: &str = "hero-guided-peel";
/// Upper bound on planned layers (including `sky_base`).
pub const MAX_HERO_LAYERS: usize = 12;
/// Upper bound on concurrent raster edits regardless of what the caller requests.
pub const MAX_HERO_CONCURRENCY: usize = 8;

const MAX_HERO_BYTES: usize = 32 * 1024 * 1024;
const MIN_HERO_SIDE: u32 = 32;
const MAX_HERO_SIDE: u32 = 4096;
const MAX_EDIT_BYTES: usize = 64 * 1024 * 1024;
const MAX_EDIT_SIDE: u32 = 8192;
const MAX_LABEL_CHARS: usize = 64;
const MAX_INSTRUCTION_CHARS: usize = 600;
const MAX_SCENE_CHARS: usize = 400;
const DIRECTOR_ATTEMPTS: usize = 2;
const EDIT_ATTEMPTS: usize = 2;
const DIRECTOR_TIMEOUT: Duration = Duration::from_secs(120);
const EDIT_TIMEOUT: Duration = Duration::from_secs(240);
/// Relative aspect-ratio tolerance between the Hero and an edit before it is rescaled.
const ASPECT_TOLERANCE: f64 = 0.06;
/// A peeled layer must key out at least this fraction of the frame (proves a `#FF00FF` background).
const MIN_KEYED_FRACTION: f64 = 0.02;
/// A peeled layer must keep at least this many clearly visible pixels.
const MIN_VISIBLE_PIXELS: usize = 16;
/// The opaque base may contain at most this fraction of chroma-key-coloured pixels.
const MAX_BASE_KEY_FRACTION: f64 = 0.01;

/// Semantic multiplane role of one peeled layer. Layer ids are `<role>_<index>`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HeroRole {
    SkyBase,
    Clouds,
    Far,
    Mid,
    Light,
    Near,
    Tree,
    Trunk,
    Canopy,
    Character,
    Butterfly,
    Bird,
    Foreground,
}

impl HeroRole {
    pub const ALL: [HeroRole; 13] = [
        Self::SkyBase,
        Self::Clouds,
        Self::Far,
        Self::Mid,
        Self::Light,
        Self::Near,
        Self::Tree,
        Self::Trunk,
        Self::Canopy,
        Self::Character,
        Self::Butterfly,
        Self::Bird,
        Self::Foreground,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::SkyBase => "sky_base",
            Self::Clouds => "clouds",
            Self::Far => "far",
            Self::Mid => "mid",
            Self::Light => "light",
            Self::Near => "near",
            Self::Tree => "tree",
            Self::Trunk => "trunk",
            Self::Canopy => "canopy",
            Self::Character => "character",
            Self::Butterfly => "butterfly",
            Self::Bird => "bird",
            Self::Foreground => "foreground",
        }
    }

    /// Strict parse: exact lowercase role name only (surrounding whitespace ignored).
    pub fn parse(raw: &str) -> Option<Self> {
        let t = raw.trim();
        Self::ALL.iter().copied().find(|r| r.as_str() == t)
    }

    /// Depth band for scenery roles (must be non-decreasing back-to-front). Actors (trees,
    /// character, creatures) and `light` (bound to its `mid`) are placed freely.
    fn scenery_rank(self) -> Option<u8> {
        match self {
            Self::SkyBase => Some(0),
            Self::Clouds => Some(1),
            Self::Far => Some(2),
            Self::Mid => Some(3),
            Self::Near => Some(5),
            Self::Foreground => Some(10),
            _ => None,
        }
    }

    /// Aggressive global despill for fine foliage/wood edges where the key shows through gaps;
    /// edge-only despill elsewhere so pink/purple subject colours survive.
    fn global_despill(self) -> bool {
        matches!(self, Self::Tree | Self::Trunk | Self::Canopy | Self::Foreground)
    }

    fn edit_hint(self) -> &'static str {
        match self {
            Self::SkyBase => "",
            Self::Clouds => "Only the clouds, with their soft edges intact.",
            Self::Far => "Only the farthest scenery band (distant hills/mountains/skyline).",
            Self::Mid => "Only the middle-distance scenery band and the structures standing on it.",
            Self::Light => "Only the emitted light itself (lit windows, lanterns, glow halos), without the surfaces or buildings around it.",
            Self::Near => "Only the near scenery band (closest hills/ground before the foreground).",
            Self::Tree => "The whole tree (trunk, branches and leaves) as one piece.",
            Self::Trunk => "Bare wood only: the trunk and branches with NO leaves at all; reconstruct the wood hidden by the canopy.",
            Self::Canopy => "Leaves only: NO trunk and NO branches; magenta must show through the gaps between leaves.",
            Self::Character => "The whole figure as a single piece, including clothing, hair and anything held.",
            Self::Butterfly => "Only the butterfly (or butterflies), wings fully reconstructed.",
            Self::Bird => "Only the bird (or flock), wings fully reconstructed.",
            Self::Foreground => "Only the nearest foreground framing elements (grass, flowers, rocks at the frame edge).",
        }
    }
}

/// One validated, planned layer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeroLayerPlan {
    pub role: HeroRole,
    pub label: String,
    pub instruction: String,
}

/// Validated back-to-front multiplane plan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeroScenePlan {
    pub scene: String,
    pub layers: Vec<HeroLayerPlan>,
}

impl HeroScenePlan {
    /// Safe, unique layer id: `<role>_<index>` (e.g. `sky_base_0`, `trunk_6`, `canopy_7`).
    pub fn layer_id(&self, idx: usize) -> String {
        format!("{}_{}", self.layers[idx].role.as_str(), idx)
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawPlan {
    #[serde(default)]
    scene: Option<String>,
    layers: Vec<RawLayer>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawLayer {
    role: String,
    label: String,
    instruction: String,
}

fn collapse_whitespace(raw: &str) -> String {
    raw.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn validate_label(idx: usize, raw: &str) -> Result<String, String> {
    if raw.chars().any(char::is_control) {
        return Err(format!("layers[{idx}].label contains control characters."));
    }
    let label = raw.trim();
    if label.is_empty() {
        return Err(format!("layers[{idx}].label is empty."));
    }
    if label.chars().count() > MAX_LABEL_CHARS {
        return Err(format!("layers[{idx}].label exceeds {MAX_LABEL_CHARS} characters."));
    }
    Ok(label.to_string())
}

fn validate_prose(field: &str, raw: &str, max: usize, required: bool) -> Result<String, String> {
    let text = collapse_whitespace(raw);
    if text.chars().any(char::is_control) {
        return Err(format!("{field} contains control characters."));
    }
    if required && text.is_empty() {
        return Err(format!("{field} is empty."));
    }
    if text.chars().count() > max {
        return Err(format!("{field} exceeds {max} characters."));
    }
    Ok(text)
}

/// Strictly validate a director reply into a [`HeroScenePlan`].
pub fn validate_scene_plan(value: &Value) -> Result<HeroScenePlan, String> {
    if !value.is_object() {
        return Err("Director reply must be a JSON object {\"scene\", \"layers\"}.".to_string());
    }
    let raw: RawPlan = serde_json::from_value(value.clone())
        .map_err(|e| format!("Director reply does not match the plan schema: {e}"))?;
    if raw.layers.is_empty() {
        return Err("Director plan has no layers (sky_base is required).".to_string());
    }
    if raw.layers.len() > MAX_HERO_LAYERS {
        return Err(format!(
            "Director plan has {} layers (max {MAX_HERO_LAYERS}).",
            raw.layers.len()
        ));
    }
    let scene = validate_prose("scene", raw.scene.as_deref().unwrap_or(""), MAX_SCENE_CHARS, false)?;

    let mut layers = Vec::with_capacity(raw.layers.len());
    let mut seen_labels: Vec<String> = Vec::new();
    for (idx, layer) in raw.layers.iter().enumerate() {
        let role = HeroRole::parse(&layer.role).ok_or_else(|| {
            format!("layers[{idx}].role \"{}\" is not an allowed role.", layer.role.trim())
        })?;
        let label = validate_label(idx, &layer.label)?;
        let key = label.to_lowercase();
        if seen_labels.contains(&key) {
            return Err(format!("layers[{idx}].label \"{label}\" is not unique."));
        }
        seen_labels.push(key);
        let instruction = validate_prose(
            &format!("layers[{idx}].instruction"),
            &layer.instruction,
            MAX_INSTRUCTION_CHARS,
            true,
        )?;
        layers.push(HeroLayerPlan {
            role,
            label,
            instruction,
        });
    }

    if layers[0].role != HeroRole::SkyBase {
        return Err("layers[0].role must be \"sky_base\" (the opaque full-frame base).".to_string());
    }
    let mut last_rank = 0u8;
    let mut characters = 0usize;
    for idx in 1..layers.len() {
        let role = layers[idx].role;
        let prev = layers[idx - 1].role;
        let next = layers.get(idx + 1).map(|l| l.role);
        match role {
            HeroRole::SkyBase => {
                return Err(format!("layers[{idx}]: sky_base must appear exactly once, first."));
            }
            HeroRole::Light if prev != HeroRole::Mid => {
                return Err(format!(
                    "layers[{idx}]: a light layer must immediately follow its mid layer."
                ));
            }
            HeroRole::Trunk if next != Some(HeroRole::Canopy) => {
                return Err(format!(
                    "layers[{idx}]: trunk must be immediately followed by its canopy."
                ));
            }
            HeroRole::Canopy if prev != HeroRole::Trunk => {
                return Err(format!(
                    "layers[{idx}]: canopy must immediately follow its trunk."
                ));
            }
            HeroRole::Character => {
                characters += 1;
                if characters > 1 {
                    return Err("At most one character layer is allowed.".to_string());
                }
            }
            _ => {}
        }
        if let Some(rank) = role.scenery_rank() {
            if rank < last_rank {
                return Err(format!(
                    "layers[{idx}]: scenery role \"{}\" is out of back-to-front order.",
                    role.as_str()
                ));
            }
            last_rank = rank;
        }
    }
    Ok(HeroScenePlan { scene, layers })
}

const DIRECTOR_SYSTEM_PROMPT: &str = "You are the art director of a multiplane parallax rig. \
You receive ONE finished painting (the Hero). Plan how to peel it into independent layers that, \
stacked back-to-front, recreate the Hero exactly. Reply with STRICT JSON only (no prose, no \
markdown) of the form {\"scene\": string, \"layers\": [{\"role\": string, \"label\": string, \
\"instruction\": string}]} and no other keys.\n\
Rules:\n\
- layers are ordered back (farthest) to front (nearest); at most 12 layers.\n\
- layers[0].role must be \"sky_base\": the full-frame opaque backdrop holding the sky and \
everything you do not peel. sky_base appears exactly once.\n\
- Allowed roles: sky_base, clouds, far, mid, light, near, tree, trunk, canopy, character, \
butterfly, bird, foreground. Only use roles for elements actually visible in the Hero; apart \
from sky_base no role is required. Never invent elements.\n\
- Scenery roles keep depth order: clouds, then far, then mid, then near, then foreground \
(each optional and repeatable).\n\
- light = emitted glow (lit windows, lanterns, halos) belonging to a mid layer; a light layer \
must come immediately after its mid layer.\n\
- Split every prominent tree into two consecutive layers: trunk (bare wood: trunk and branches \
only, no leaves) immediately followed by canopy (only leaves). Use tree only for small or \
distant trees that move as one piece.\n\
- character = the single main figure as ONE layer with all its parts; at most one character.\n\
- butterfly / bird = one layer per creature or flock that is visible.\n\
- label: short unique human-readable name, at most 64 characters.\n\
- instruction: one precise sentence telling an image editor exactly which pixels belong to \
this layer (location, shape, colours) and which hidden parts must be reconstructed.\n\
- scene: one sentence describing the whole painting.";

fn director_user_prompt(width: u32, height: u32, rejection: Option<&str>) -> String {
    let mut prompt = format!(
        "The attached Hero painting is {width}x{height} pixels. Plan its multiplane layers."
    );
    if let Some(err) = rejection {
        prompt.push_str(&format!(
            "\nYour previous reply was rejected: {err}\nReply again with corrected strict JSON only."
        ));
    }
    prompt
}

fn join_labels<'a>(labels: impl Iterator<Item = &'a str>) -> String {
    let all: Vec<String> = labels.map(|l| format!("\"{l}\"")).collect();
    if all.is_empty() {
        "nothing".to_string()
    } else {
        all.join(", ")
    }
}

/// Build the raster-edit instruction for layer `idx` of `plan` (always applied to the Hero).
pub fn build_edit_prompt(plan: &HeroScenePlan, idx: usize, width: u32, height: u32) -> String {
    let layer = &plan.layers[idx];
    let id = plan.layer_id(idx);
    let others = join_labels(
        plan.layers
            .iter()
            .enumerate()
            .filter(|(i, _)| *i != idx)
            .map(|(_, l)| l.label.as_str()),
    );
    let scene = if plan.scene.is_empty() {
        String::new()
    } else {
        format!(" Scene: {}", plan.scene)
    };
    if layer.role == HeroRole::SkyBase {
        return format!(
            "[layer {id}] Edit the attached Hero painting ({width}x{height}).{scene} Produce the \
SKY BASE plate of a multiplane rig: one complete, fully opaque, full-frame image containing \
only \"{label}\": {instruction} Remove these elements entirely: {others}. Repaint everything \
they covered so the plate is continuous and complete, as if they were never there (continue \
sky, horizon and ground naturally). Keep the Hero's exact framing, composition, perspective, \
lighting, palette and painterly brushwork, at the same aspect ratio. No transparency, no \
magenta, no borders, no text.",
            label = layer.label,
            instruction = layer.instruction,
        );
    }
    let nearer = join_labels(plan.layers[idx + 1..].iter().map(|l| l.label.as_str()));
    format!(
        "[layer {id}] Edit the attached Hero painting ({width}x{height}).{scene} Isolate ONE layer \
of a multiplane rig: \"{label}\" (role {role}): {instruction} {hint} Keep it at exactly the \
same position, scale, outline, lighting and painterly style as in the Hero. Reconstruct any \
part of it hidden behind {nearer} so it is whole. Replace EVERYTHING else (including {others} \
and the sky) with flat, uniform pure magenta #FF00FF (RGB 255,0,255): no gradients, shadows, \
glow, texture or outlines on the magenta. Never use magenta or pink inside the element. Same \
aspect ratio, no text, no borders.",
        label = layer.label,
        role = layer.role.as_str(),
        instruction = layer.instruction,
        hint = layer.role.edit_hint(),
    )
}

/// Decoded, validated Hero plus its PNG reference for the director and every edit.
struct HeroInput {
    width: u32,
    height: u32,
    reference: VisionImageInput,
}

fn bounded_reader(bytes: &[u8], max_side: u32) -> Result<image::DynamicImage, String> {
    let mut reader = image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|e| format!("unreadable image: {e}"))?;
    if reader.format().is_none() {
        return Err("not a raster image (PNG/JPEG/WebP/GIF expected)".to_string());
    }
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(max_side);
    limits.max_image_height = Some(max_side);
    reader.limits(limits);
    reader.decode().map_err(|e| format!("image decode failed: {e}"))
}

fn encode_png(img: &image::DynamicImage) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    img.write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png)
        .map_err(|e| format!("PNG encode failed: {e}"))?;
    Ok(out)
}

fn prepare_hero(image_bytes: &[u8]) -> Result<HeroInput, String> {
    if image_bytes.is_empty() {
        return Err("Hero peel: hero image is empty.".to_string());
    }
    if image_bytes.len() > MAX_HERO_BYTES {
        return Err(format!("Hero peel: hero image exceeds {MAX_HERO_BYTES} bytes."));
    }
    let img = bounded_reader(image_bytes, MAX_HERO_SIDE).map_err(|e| format!("Hero peel: {e}"))?;
    let (width, height) = (img.width(), img.height());
    if width < MIN_HERO_SIDE || height < MIN_HERO_SIDE {
        return Err(format!(
            "Hero peel: hero image {width}x{height} is smaller than {MIN_HERO_SIDE}px."
        ));
    }
    let png = encode_png(&image::DynamicImage::ImageRgb8(img.to_rgb8()))?;
    Ok(HeroInput {
        width,
        height,
        reference: VisionImageInput {
            mime_type: "image/png".to_string(),
            data_base64: B64.encode(png),
        },
    })
}

async fn direct_scene_plan_with_host(
    host: &dyn HostCapabilities,
    hero: &HeroInput,
) -> Result<HeroScenePlan, String> {
    let images = std::slice::from_ref(&hero.reference);
    let mut rejection: Option<String> = None;
    for _ in 0..DIRECTOR_ATTEMPTS {
        let user = director_user_prompt(hero.width, hero.height, rejection.as_deref());
        let reply = tokio::time::timeout(
            DIRECTOR_TIMEOUT,
            host.inference_json(DIRECTOR_SYSTEM_PROMPT, &user, images),
        )
        .await
        .map_err(|_| "Hero peel director timed out.".to_string())?;
        let err = match reply {
            Ok(value) => match validate_scene_plan(&value) {
                Ok(plan) => return Ok(plan),
                Err(e) => e,
            },
            Err(e) => format!("director call failed: {e}"),
        };
        rejection = Some(err);
    }
    Err(format!(
        "Hero peel director produced no valid plan after {DIRECTOR_ATTEMPTS} attempts: {}",
        rejection.unwrap_or_default()
    ))
}

/// One validated, finalized layer at Hero dimensions.
struct FinalLayer {
    raw_dims: (u32, u32),
    png: Vec<u8>,
}

fn is_key_coloured(r: u8, g: u8, b: u8) -> bool {
    r >= 200 && b >= 200 && g <= 60
}

/// Decode an edit, validate aspect against the Hero, rescale to Hero dimensions and produce the
/// final RGBA PNG (opaque base, or chroma-keyed + despilled peeled layer). Pure + CPU-bound.
fn finalize_layer(
    id: &str,
    role: HeroRole,
    bytes: &[u8],
    width: u32,
    height: u32,
) -> Result<FinalLayer, String> {
    if bytes.is_empty() {
        return Err(format!("{id}: edit returned no bytes."));
    }
    if bytes.len() > MAX_EDIT_BYTES {
        return Err(format!("{id}: edit exceeds {MAX_EDIT_BYTES} bytes."));
    }
    let img = bounded_reader(bytes, MAX_EDIT_SIDE).map_err(|e| format!("{id}: {e}"))?;
    let raw_dims = (img.width(), img.height());
    if raw_dims.0 == 0 || raw_dims.1 == 0 {
        return Err(format!("{id}: edit has zero dimensions."));
    }
    let hero_aspect = f64::from(width) / f64::from(height);
    let aspect = f64::from(raw_dims.0) / f64::from(raw_dims.1);
    if ((aspect - hero_aspect) / hero_aspect).abs() > ASPECT_TOLERANCE {
        return Err(format!(
            "{id}: edit is {}x{} but the Hero is {width}x{height} (aspect mismatch).",
            raw_dims.0, raw_dims.1
        ));
    }
    let has_alpha = img.color().has_alpha();
    let needs_resize = raw_dims != (width, height);
    let total = (width as usize) * (height as usize);

    if role == HeroRole::SkyBase {
        let mut rgba = img.to_rgba8();
        if needs_resize {
            rgba = image::imageops::resize(
                &rgba,
                width,
                height,
                image::imageops::FilterType::CatmullRom,
            );
        }
        if has_alpha && rgba.pixels().any(|p| p[3] < 255) {
            return Err(format!("{id}: base plate must be fully opaque."));
        }
        let keyed = rgba.pixels().filter(|p| is_key_coloured(p[0], p[1], p[2])).count();
        if keyed as f64 > total as f64 * MAX_BASE_KEY_FRACTION {
            return Err(format!("{id}: base plate contains #FF00FF chroma key."));
        }
        // Resampling never introduces translucency here, but pin alpha to be exact.
        for p in rgba.pixels_mut() {
            p[3] = 255;
        }
        let png = encode_png(&image::DynamicImage::ImageRgba8(rgba))?;
        return Ok(FinalLayer { raw_dims, png });
    }

    // Peeled layers are keyed from opaque RGB. Models that answer with real alpha instead of the
    // key are composited over #FF00FF straight into RGB so the single shared chroma/despill path
    // handles every peeled layer; opaque edits convert directly.
    let mut rgb = if has_alpha {
        let rgba = img.to_rgba8();
        image::RgbImage::from_fn(raw_dims.0, raw_dims.1, |x, y| {
            let p = rgba.get_pixel(x, y);
            let a = u16::from(p[3]);
            let inv = 255 - a;
            image::Rgb([
                ((u16::from(p[0]) * a + 255 * inv + 127) / 255) as u8,
                ((u16::from(p[1]) * a + 127) / 255) as u8,
                ((u16::from(p[2]) * a + 255 * inv + 127) / 255) as u8,
            ])
        })
    } else {
        img.to_rgb8()
    };
    drop(img);
    if needs_resize {
        rgb = image::imageops::resize(&rgb, width, height, image::imageops::FilterType::Triangle);
    }

    // Prove a real #FF00FF key background BEFORE keying/despill: an opaque non-magenta image with
    // a few purple-ish pixels must not be accepted just because the soft keyer thins some of it.
    // Real-alpha edits pass naturally (fully transparent pixels composited to exact #FF00FF).
    let key_pixels = rgb.pixels().filter(|p| is_key_coloured(p[0], p[1], p[2])).count();
    if (key_pixels as f64) < total as f64 * MIN_KEYED_FRACTION {
        return Err(format!(
            "{id}: no #FF00FF key background found (layer would cover the frame)."
        ));
    }

    let keyed_src = encode_png(&image::DynamicImage::ImageRgb8(rgb))?;
    let png = chroma_key_magenta_to_rgba(&keyed_src, role.global_despill())
        .map_err(|e| format!("{id}: {e}"))?;
    let out = image::load_from_memory(&png)
        .map_err(|e| format!("{id}: keyed layer decode failed: {e}"))?
        .to_rgba8();
    if out.dimensions() != (width, height) {
        return Err(format!("{id}: keyed layer dimensions changed."));
    }
    let transparent = out.pixels().filter(|p| p[3] == 0).count();
    let visible = out.pixels().filter(|p| p[3] >= 128).count();
    if (transparent as f64) < total as f64 * MIN_KEYED_FRACTION {
        return Err(format!(
            "{id}: no #FF00FF key background found (layer would cover the frame)."
        ));
    }
    if visible < MIN_VISIBLE_PIXELS {
        return Err(format!("{id}: layer is empty after chroma keying."));
    }
    Ok(FinalLayer { raw_dims, png })
}

async fn edit_layer_with_host(
    host: &dyn HostCapabilities,
    hero: &HeroInput,
    id: &str,
    role: HeroRole,
    prompt: &str,
) -> Result<FinalLayer, String> {
    let refs = std::slice::from_ref(&hero.reference);
    let mut last_err = String::new();
    for _ in 0..EDIT_ATTEMPTS {
        let edit = tokio::time::timeout(EDIT_TIMEOUT, host.edit_image(prompt, refs)).await;
        let bytes = match edit {
            Err(_) => {
                last_err = format!("{id}: raster edit timed out.");
                continue;
            }
            Ok(Err(e)) => {
                last_err = format!("{id}: raster edit failed: {e}");
                continue;
            }
            Ok(Ok(bytes)) => bytes,
        };
        let (owned_id, w, h) = (id.to_string(), hero.width, hero.height);
        let finalized =
            tokio::task::spawn_blocking(move || finalize_layer(&owned_id, role, &bytes, w, h))
                .await
                .map_err(|e| format!("{id}: layer finalize task failed: {e}"))?;
        match finalized {
            Ok(layer) => return Ok(layer),
            Err(e) => last_err = e,
        }
    }
    Err(last_err)
}

/// Plan + peel the Hero into back-to-front multiplane layers using generic [`HostCapabilities`]
/// (`inference_json` + `edit_image`). Fails closed: either every layer validates or an error is
/// returned.
pub async fn peel_hero_with_host(
    host: &dyn HostCapabilities,
    image_bytes: &[u8],
    max_concurrency: usize,
) -> Result<VisionResult, String> {
    let cancel = host.cancellation();
    if cancel.is_cancelled() {
        return Err("Hero peel cancelled.".to_string());
    }
    let hero = prepare_hero(image_bytes)?;
    let plan = tokio::select! {
        biased;
        _ = cancel.cancelled() => return Err("Hero peel cancelled.".to_string()),
        res = direct_scene_plan_with_host(host, &hero) => res?,
    };
    let budget_cap = host.budget().max_concurrency.max(1);
    let limit = max_concurrency.clamp(1, MAX_HERO_CONCURRENCY).min(budget_cap);
    let n = plan.layers.len();

    // Build every job eagerly from owned data (index, id, prompt, Copy role) so no future borrows
    // through a higher-ranked iterator closure; futures stay lazy until `buffer_unordered` polls
    // them, so at most `limit` edits are in flight at once.
    let hero_ref = &hero;
    let mut jobs = Vec::with_capacity(n);
    for idx in 0..n {
        let id = plan.layer_id(idx);
        let prompt = build_edit_prompt(&plan, idx, hero.width, hero.height);
        let role = plan.layers[idx].role;
        jobs.push(async move {
            let res = edit_layer_with_host(host, hero_ref, &id, role, &prompt).await;
            (idx, res)
        });
    }
    let mut pending = stream::iter(jobs).buffer_unordered(limit);
    let mut slots: Vec<Option<FinalLayer>> = (0..n).map(|_| None).collect();
    loop {
        let next = tokio::select! {
            biased;
            _ = cancel.cancelled() => return Err("Hero peel cancelled.".to_string()),
            item = pending.next() => item,
        };
        let Some((idx, res)) = next else {
            break;
        };
        // Fail fast: dropping `pending` cancels every in-flight edit; nothing partial escapes.
        slots[idx] = Some(res.map_err(|e| format!("Hero peel failed: {e}"))?);
    }

    let finals: Vec<FinalLayer> = slots
        .into_iter()
        .enumerate()
        .map(|(idx, s)| s.ok_or_else(|| format!("Hero peel failed: layer {idx} missing.")))
        .collect::<Result<_, _>>()?;
    let first_dims = finals[0].raw_dims;
    if let Some((idx, _)) = finals
        .iter()
        .enumerate()
        .find(|(_, l)| l.raw_dims != first_dims)
    {
        return Err(format!(
            "Hero peel failed: {} was edited at {}x{} but {} at {}x{}; layers would not register.",
            plan.layer_id(idx),
            finals[idx].raw_dims.0,
            finals[idx].raw_dims.1,
            plan.layer_id(0),
            first_dims.0,
            first_dims.1
        ));
    }

    let layers: Vec<VisionLayerOutput> = finals
        .into_iter()
        .enumerate()
        .map(|(idx, l)| VisionLayerOutput {
            id: plan.layer_id(idx),
            label: plan.layers[idx].label.clone(),
            mime_type: "image/png".to_string(),
            bytes: l.png,
        })
        .collect();
    let cutout_png = plan
        .layers
        .iter()
        .position(|l| l.role == HeroRole::Character)
        .map(|idx| layers[idx].bytes.clone());
    Ok(VisionResult {
        provider: HERO_PEEL_PROVIDER.to_string(),
        mask_png: None,
        cutout_png,
        layers,
    })
}

#[cfg(test)]
pub(crate) async fn peel_hero(
    designer: &dyn crate::designer::DesignerProvider,
    image_bytes: &[u8],
    max_concurrency: usize,
) -> Result<VisionResult, String> {
    struct DesignerAsHost<'a>(&'a dyn crate::designer::DesignerProvider);
    impl HostCapabilities for DesignerAsHost<'_> {
        fn read_artifact(&self, _: &str) -> Result<(String, Vec<u8>), String> {
            Err("unused".into())
        }
        fn write_artifact(
            &self,
            _: &[u8],
            _: &str,
            _: &str,
            _: crate::exploration::protocol::ArtifactRole,
            _: &str,
            _: u32,
            _: Vec<String>,
        ) -> Result<crate::exploration::protocol::ArtifactRef, String> {
            Err("unused".into())
        }
        fn has_inference(&self) -> bool {
            true
        }
        fn inference_json<'a>(
            &'a self,
            system_prompt: &'a str,
            user_prompt: &'a str,
            images: &'a [VisionImageInput],
        ) -> crate::exploration::protocol::CapInferenceFuture<'a> {
            self.0.vision_json(system_prompt, user_prompt, images)
        }
        fn has_image_generation(&self) -> bool {
            true
        }
        fn generate_image<'a>(
            &'a self,
            prompt: &'a str,
            reference_images: &'a [VisionImageInput],
        ) -> crate::exploration::protocol::CapImageFuture<'a> {
            self.0.generate_image(prompt, reference_images)
        }
        fn edit_image<'a>(
            &'a self,
            prompt: &'a str,
            reference_images: &'a [VisionImageInput],
        ) -> crate::exploration::protocol::CapImageFuture<'a> {
            self.0.edit_image(prompt, reference_images)
        }
        fn vision_guarantees(&self) -> crate::exploration::protocol::VisionGuarantees {
            Default::default()
        }
        fn run_vision<'a>(
            &'a self,
            _: crate::vision::VisionOp,
            _: &'a [u8],
        ) -> crate::exploration::protocol::CapVisionFuture<'a> {
            Box::pin(async { Err("unused".into()) })
        }
        fn validate_pc_draft(
            &self,
            _: &std::collections::BTreeMap<String, String>,
        ) -> Result<Vec<String>, String> {
            Ok(Vec::new())
        }
        fn cancellation(&self) -> crate::exploration::protocol::CancellationSignal {
            Default::default()
        }
        fn budget(&self) -> crate::exploration::protocol::ExecutionBudget {
            crate::exploration::protocol::ExecutionBudget {
                max_concurrency: MAX_HERO_CONCURRENCY,
                ..Default::default()
            }
        }
        fn emit(&self, _: crate::exploration::protocol::EngineEvent) {}
    }
    peel_hero_with_host(&DesignerAsHost(designer), image_bytes, max_concurrency).await
}

#[cfg(test)]
pub(crate) mod test_support {
    //! Deterministic fake designer for Hero-peel tests (no network, no models).

    use std::collections::VecDeque;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;

    use parking_lot::Mutex;
    use serde_json::{json, Value};

    use crate::designer::{
        DesignerCapabilities, DesignerFuture, DesignerProvider, DesignerTurnInput,
        GenerateImageFuture, VisionImageInput, VisionJsonFuture,
    };

    /// What one fake raster edit returns.
    pub enum FakeEdit {
        /// Correct output for the role (opaque base / magenta-keyed element) at `w`x`h`.
        Correct { w: u32, h: u32 },
        Bytes(Vec<u8>),
        Fail(String),
    }

    pub struct EditCall {
        pub id: String,
        pub role: String,
        pub attempt: usize,
    }

    type EditFn = Box<dyn Fn(&EditCall) -> FakeEdit + Send + Sync>;

    pub struct FakeHeroDesigner {
        director_replies: Mutex<VecDeque<Result<Value, String>>>,
        edit_fn: EditFn,
        pub director_calls: AtomicUsize,
        pub edit_calls: AtomicUsize,
        pub in_flight: AtomicUsize,
        pub max_in_flight: AtomicUsize,
        pub refs_seen: Mutex<Vec<String>>,
        attempts: Mutex<std::collections::HashMap<String, usize>>,
        /// Per-layer delay (ms) so later layers can finish before earlier ones.
        pub delay_ms: Box<dyn Fn(usize) -> u64 + Send + Sync>,
    }

    impl FakeHeroDesigner {
        pub fn new(
            director_replies: Vec<Result<Value, String>>,
            edit_fn: impl Fn(&EditCall) -> FakeEdit + Send + Sync + 'static,
        ) -> Arc<Self> {
            Self::with_delay(director_replies, edit_fn, |_| 0)
        }

        pub fn with_delay(
            director_replies: Vec<Result<Value, String>>,
            edit_fn: impl Fn(&EditCall) -> FakeEdit + Send + Sync + 'static,
            delay_ms: impl Fn(usize) -> u64 + Send + Sync + 'static,
        ) -> Arc<Self> {
            Arc::new(Self {
                director_replies: Mutex::new(director_replies.into()),
                edit_fn: Box::new(edit_fn),
                director_calls: AtomicUsize::new(0),
                edit_calls: AtomicUsize::new(0),
                in_flight: AtomicUsize::new(0),
                max_in_flight: AtomicUsize::new(0),
                refs_seen: Mutex::new(Vec::new()),
                attempts: Mutex::new(std::collections::HashMap::new()),
                delay_ms: Box::new(delay_ms),
            })
        }
    }

    pub fn layer(role: &str, label: &str) -> Value {
        json!({ "role": role, "label": label, "instruction": format!("The {label} exactly as painted.") })
    }

    pub fn plan(layers: Vec<Value>) -> Value {
        json!({ "scene": "A quiet painted valley at dusk.", "layers": layers })
    }

    pub fn png(img: image::DynamicImage) -> Vec<u8> {
        let mut out = Vec::new();
        img.write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png)
            .unwrap();
        out
    }

    pub fn hero_png(w: u32, h: u32) -> Vec<u8> {
        png(image::DynamicImage::ImageRgb8(image::RgbImage::from_fn(w, h, |x, y| {
            image::Rgb([(x * 2) as u8, 90 + (y as u8 / 2), 160])
        })))
    }

    pub fn base_png(w: u32, h: u32) -> Vec<u8> {
        png(image::DynamicImage::ImageRgb8(image::RgbImage::from_fn(w, h, |_, y| {
            image::Rgb([70, 120 + (y % 60) as u8, 200])
        })))
    }

    /// Distinct non-magenta colour per layer index (g > min(r, b) so it never keys out).
    pub fn element_color(idx: usize) -> [u8; 3] {
        let i = idx as u8;
        [20 + i * 15, 120 + i * 8, 30 + i * 5]
    }

    /// Magenta key everywhere except a centred block in [`element_color`].
    pub fn keyed_png(w: u32, h: u32, idx: usize) -> Vec<u8> {
        let c = element_color(idx);
        png(image::DynamicImage::ImageRgb8(image::RgbImage::from_fn(w, h, |x, y| {
            if x >= w / 4 && x < 3 * w / 4 && y >= h / 4 && y < 3 * h / 4 {
                image::Rgb(c)
            } else {
                image::Rgb([255, 0, 255])
            }
        })))
    }

    fn parse_layer_tag(prompt: &str) -> Option<(String, String, usize)> {
        let rest = prompt.strip_prefix("[layer ")?;
        let id = &rest[..rest.find(']')?];
        let (role, idx) = id.rsplit_once('_')?;
        Some((id.to_string(), role.to_string(), idx.parse().ok()?))
    }

    impl DesignerProvider for FakeHeroDesigner {
        fn capabilities(&self) -> DesignerCapabilities {
            DesignerCapabilities {
                ready: true,
                provider: "fake-hero".to_string(),
                model: "fake".to_string(),
                ..DesignerCapabilities::default()
            }
        }

        fn turn<'a>(&'a self, _input: &'a DesignerTurnInput) -> DesignerFuture<'a> {
            Box::pin(async { Err("unused".to_string()) })
        }

        fn vision_json<'a>(
            &'a self,
            system_prompt: &'a str,
            _user_prompt: &'a str,
            images: &'a [VisionImageInput],
        ) -> VisionJsonFuture<'a> {
            Box::pin(async move {
                self.director_calls.fetch_add(1, Ordering::SeqCst);
                assert!(system_prompt.contains("sky_base"));
                assert_eq!(images.len(), 1, "director must see exactly the Hero");
                self.refs_seen.lock().push(images[0].data_base64.clone());
                self.director_replies
                    .lock()
                    .pop_front()
                    .unwrap_or_else(|| Err("no scripted director reply".to_string()))
            })
        }

        fn generate_image<'a>(
            &'a self,
            _prompt: &'a str,
            _reference_images: &'a [VisionImageInput],
        ) -> GenerateImageFuture<'a> {
            panic!("hero peel must never use generate_image (SVG fallback)")
        }

        fn edit_image<'a>(
            &'a self,
            prompt: &'a str,
            reference_images: &'a [VisionImageInput],
        ) -> GenerateImageFuture<'a> {
            Box::pin(async move {
                let (id, role, idx) = parse_layer_tag(prompt).expect("edit prompt carries layer tag");
                assert_eq!(reference_images.len(), 1, "every edit conditions on the Hero only");
                self.refs_seen.lock().push(reference_images[0].data_base64.clone());
                let attempt = {
                    let mut a = self.attempts.lock();
                    let n = a.entry(id.clone()).or_insert(0);
                    let cur = *n;
                    *n += 1;
                    cur
                };
                self.edit_calls.fetch_add(1, Ordering::SeqCst);
                let now = self.in_flight.fetch_add(1, Ordering::SeqCst) + 1;
                self.max_in_flight.fetch_max(now, Ordering::SeqCst);
                let delay = (self.delay_ms)(idx);
                if delay > 0 {
                    tokio::time::sleep(std::time::Duration::from_millis(delay)).await;
                } else {
                    tokio::task::yield_now().await;
                }
                self.in_flight.fetch_sub(1, Ordering::SeqCst);
                let call = EditCall { id, role: role.clone(), attempt };
                match (self.edit_fn)(&call) {
                    FakeEdit::Correct { w, h } => Ok(if role == "sky_base" {
                        base_png(w, h)
                    } else {
                        keyed_png(w, h, idx)
                    }),
                    FakeEdit::Bytes(b) => Ok(b),
                    FakeEdit::Fail(e) => Err(e),
                }
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::Ordering;

    use serde_json::json;

    use super::test_support::*;
    use super::*;
    use crate::vision::{AutoVisionProvider, VisionProvider};

    const W: u32 = 96;
    const H: u32 = 64;

    fn canonical_plan() -> Value {
        plan(vec![
            layer("sky_base", "Dusk sky"),
            layer("clouds", "Drifting clouds"),
            layer("far", "Far blue hills"),
            layer("mid", "Cottage meadow"),
            layer("light", "Cottage windows"),
            layer("near", "Near hill"),
            layer("trunk", "Oak trunk"),
            layer("canopy", "Oak leaves"),
            layer("character", "Traveler"),
            layer("butterfly", "Blue butterfly"),
            layer("bird", "Swallow"),
            layer("foreground", "Wildflowers"),
        ])
    }

    fn decode(bytes: &[u8]) -> image::RgbaImage {
        image::load_from_memory(bytes).unwrap().to_rgba8()
    }

    #[test]
    fn hero_plan_validation_accepts_canonical_rig_with_safe_role_ids() {
        let plan = validate_scene_plan(&canonical_plan()).unwrap();
        let ids: Vec<String> = (0..plan.layers.len()).map(|i| plan.layer_id(i)).collect();
        assert_eq!(
            ids,
            vec![
                "sky_base_0", "clouds_1", "far_2", "mid_3", "light_4", "near_5", "trunk_6",
                "canopy_7", "character_8", "butterfly_9", "bird_10", "foreground_11"
            ]
        );
        let alt = validate_scene_plan(&plan_with(&[
            "sky_base", "clouds", "far", "mid", "light", "near", "tree", "character", "butterfly",
            "bird", "foreground",
        ]))
        .unwrap();
        assert_eq!(alt.layer_id(6), "tree_6");
        assert_eq!(alt.layer_id(10), "foreground_10");
        for (i, l) in plan.layers.iter().enumerate() {
            let id = plan.layer_id(i);
            assert!(id.starts_with(&format!("{}_", l.role.as_str())));
            assert!(id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_'));
        }
    }

    fn plan_with(roles: &[&str]) -> Value {
        plan(
            roles
                .iter()
                .enumerate()
                .map(|(i, r)| layer(r, &format!("{r} {i}")))
                .collect(),
        )
    }

    #[test]
    fn hero_plan_without_scenery_or_creatures_is_valid() {
        assert_eq!(validate_scene_plan(&plan_with(&["sky_base"])).unwrap().layers.len(), 1);
        let p = validate_scene_plan(&plan_with(&["sky_base", "character"])).unwrap();
        assert_eq!(p.layer_id(1), "character_1");
        assert!(validate_scene_plan(&plan_with(&["sky_base", "mid", "light", "far"])).is_err());
        // Actors may sit between scenery bands; repeated scenery bands are fine.
        assert!(validate_scene_plan(&plan_with(&[
            "sky_base", "far", "bird", "far", "mid", "mid", "light", "foreground", "butterfly"
        ]))
        .is_ok());
    }

    #[test]
    fn hero_plan_validation_rejects_malformed_plans() {
        let cases: Vec<(Value, &str)> = vec![
            (json!([]), "JSON object"),
            (json!({ "layers": [] }), "no layers"),
            (plan_with(&["clouds", "sky_base"]), "layers[0].role"),
            (plan_with(&["sky_base", "sky_base"]), "exactly once"),
            (plan_with(&["sky_base", "mountains"]), "not an allowed role"),
            (plan_with(&["sky_base", "Clouds"]), "not an allowed role"),
            (plan_with(&["sky_base", "light", "mid"]), "immediately follow its mid"),
            (plan_with(&["sky_base", "mid", "near", "light"]), "immediately follow its mid"),
            (plan_with(&["sky_base", "trunk"]), "followed by its canopy"),
            (plan_with(&["sky_base", "trunk", "bird", "canopy"]), "followed by its canopy"),
            (plan_with(&["sky_base", "canopy"]), "follow its trunk"),
            (plan_with(&["sky_base", "character", "character"]), "one character"),
            (plan_with(&["sky_base", "mid", "far"]), "out of back-to-front order"),
            (plan_with(&["sky_base", "foreground", "near"]), "out of back-to-front order"),
            (plan_with(&["sky_base"; 13]), "max 12"),
            (
                json!({ "layers": [{ "role": "sky_base", "label": "Sky", "instruction": "x", "depth": 1 }] }),
                "unknown field",
            ),
            (json!({ "layers": [layer("sky_base", "Sky")], "notes": "x" }), "unknown field"),
            (json!({ "layers": [{ "role": "sky_base", "label": "Sky" }] }), "missing field"),
            (json!({ "layers": [layer("sky_base", "   ")] }), "label is empty"),
            (json!({ "layers": [layer("sky_base", "Sky\u{0007}")] }), "control characters"),
            (json!({ "layers": [layer("sky_base", &"x".repeat(65))] }), "exceeds 64"),
            (
                json!({ "layers": [layer("sky_base", "Sky"), layer("clouds", "sky")] }),
                "not unique",
            ),
            (
                json!({ "layers": [{ "role": "sky_base", "label": "Sky", "instruction": " \n " }] }),
                "instruction is empty",
            ),
            (
                json!({ "layers": [{ "role": "sky_base", "label": "Sky", "instruction": "y".repeat(601) }] }),
                "exceeds 600",
            ),
        ];
        for (value, needle) in cases {
            let err = validate_scene_plan(&value).expect_err(&format!("{value} must be rejected"));
            assert!(err.contains(needle), "expected \"{needle}\" in \"{err}\"");
        }
    }

    #[test]
    fn hero_edit_prompts_target_same_hero_with_base_and_key_rules() {
        let plan = validate_scene_plan(&canonical_plan()).unwrap();
        let base = build_edit_prompt(&plan, 0, W, H);
        assert!(base.starts_with("[layer sky_base_0]"));
        assert!(base.contains("fully opaque") && base.contains("\"Traveler\""));
        assert!(!base.contains("#FF00FF"));
        let trunk = build_edit_prompt(&plan, 6, W, H);
        assert!(trunk.starts_with("[layer trunk_6]") && trunk.contains("#FF00FF"));
        assert!(trunk.contains("NO leaves") && trunk.contains("\"Oak leaves\""));
        assert!(build_edit_prompt(&plan, 7, W, H).contains("NO trunk"));
        assert!(build_edit_prompt(&plan, 8, W, H).contains("single piece"));
        // Hidden parts are reconstructed only behind NEARER layers.
        let far = build_edit_prompt(&plan, 2, W, H);
        let behind = far.split("hidden behind ").nth(1).unwrap();
        assert!(behind.contains("\"Cottage meadow\"") && !behind.starts_with("\"Dusk sky\""));
    }

    #[tokio::test]
    async fn hero_peel_runs_bounded_concurrent_order_preserving_edits_of_same_hero() {
        let n = 12usize;
        // Later layers finish first, so completion order is the reverse of plan order.
        let fake = FakeHeroDesigner::with_delay(
            vec![Ok(canonical_plan())],
            |_| FakeEdit::Correct { w: W, h: H },
            move |idx| ((n - idx) * 4) as u64,
        );
        let hero = hero_png(W, H);
        let res = peel_hero(&*fake, &hero, 3).await.unwrap();

        assert_eq!(res.provider, HERO_PEEL_PROVIDER);
        assert_eq!(fake.director_calls.load(Ordering::SeqCst), 1);
        assert_eq!(fake.edit_calls.load(Ordering::SeqCst), n);
        assert_eq!(fake.max_in_flight.load(Ordering::SeqCst), 3, "bounded concurrency");
        let refs = fake.refs_seen.lock().clone();
        assert_eq!(refs.len(), n + 1);
        assert!(refs.windows(2).all(|w| w[0] == w[1]), "every call sees the SAME Hero");

        let ids: Vec<&str> = res.layers.iter().map(|l| l.id.as_str()).collect();
        assert_eq!(
            ids,
            vec![
                "sky_base_0", "clouds_1", "far_2", "mid_3", "light_4", "near_5", "trunk_6",
                "canopy_7", "character_8", "butterfly_9", "bird_10", "foreground_11"
            ]
        );
        assert_eq!(res.layers[8].label, "Traveler");

        let base = decode(&res.layers[0].bytes);
        assert_eq!(base.dimensions(), (W, H));
        assert!(base.pixels().all(|p| p[3] == 255), "base is fully opaque");
        for (idx, l) in res.layers.iter().enumerate().skip(1) {
            assert_eq!(l.mime_type, "image/png");
            let img = decode(&l.bytes);
            assert_eq!(img.dimensions(), (W, H));
            assert_eq!(img.get_pixel(0, 0).0, [0, 0, 0, 0], "{} key removed", l.id);
            let c = element_color(idx);
            assert_eq!(img.get_pixel(W / 2, H / 2).0, [c[0], c[1], c[2], 255], "{} in order", l.id);
        }
        assert_eq!(res.cutout_png.as_deref(), Some(res.layers[8].bytes.as_slice()));
    }

    #[tokio::test]
    async fn hero_peel_serializes_at_concurrency_one_and_clamps_zero() {
        let fake = FakeHeroDesigner::with_delay(
            vec![Ok(plan_with(&["sky_base", "far", "mid", "near"]))],
            |_| FakeEdit::Correct { w: W, h: H },
            |_| 2,
        );
        let res = peel_hero(&*fake, &hero_png(W, H), 0).await.unwrap();
        assert_eq!(res.layers.len(), 4);
        assert_eq!(fake.max_in_flight.load(Ordering::SeqCst), 1);
        assert!(res.cutout_png.is_none());
    }

    #[tokio::test]
    async fn hero_peel_rescales_matching_aspect_and_rejects_mismatch() {
        let fake = FakeHeroDesigner::new(
            vec![Ok(plan_with(&["sky_base", "mid"]))],
            |_| FakeEdit::Correct { w: W * 2, h: H * 2 },
        );
        let res = peel_hero(&*fake, &hero_png(W, H), 2).await.unwrap();
        for l in &res.layers {
            assert_eq!(decode(&l.bytes).dimensions(), (W, H));
        }

        let fake = FakeHeroDesigner::new(
            vec![Ok(plan_with(&["sky_base", "mid"]))],
            |c| {
                if c.role == "mid" {
                    FakeEdit::Correct { w: W, h: W }
                } else {
                    FakeEdit::Correct { w: W, h: H }
                }
            },
        );
        let err = peel_hero(&*fake, &hero_png(W, H), 2).await.unwrap_err();
        assert!(err.contains("mid_1") && err.contains("aspect mismatch"), "{err}");

        // Each edit matches the Hero aspect but they disagree with each other: no registration.
        let fake = FakeHeroDesigner::new(
            vec![Ok(plan_with(&["sky_base", "mid"]))],
            |c| {
                if c.role == "mid" {
                    FakeEdit::Correct { w: W * 2, h: H * 2 }
                } else {
                    FakeEdit::Correct { w: W, h: H }
                }
            },
        );
        let err = peel_hero(&*fake, &hero_png(W, H), 2).await.unwrap_err();
        assert!(err.contains("would not register"), "{err}");
    }

    #[tokio::test]
    async fn hero_peel_fails_whole_without_partial_results_on_any_layer_failure() {
        let fake = FakeHeroDesigner::new(vec![Ok(canonical_plan())], |c| {
            if c.id == "bird_10" {
                FakeEdit::Fail("model refused".to_string())
            } else {
                FakeEdit::Correct { w: W, h: H }
            }
        });
        let err = peel_hero(&*fake, &hero_png(W, H), 4).await.unwrap_err();
        assert!(err.contains("bird_10") && err.contains("model refused"), "{err}");
    }

    #[tokio::test]
    async fn hero_peel_retries_a_transient_edit_once() {
        let fake = FakeHeroDesigner::new(vec![Ok(plan_with(&["sky_base", "far", "mid"]))], |c| {
            if c.id == "far_1" && c.attempt == 0 {
                FakeEdit::Fail("503".to_string())
            } else {
                FakeEdit::Correct { w: W, h: H }
            }
        });
        let res = peel_hero(&*fake, &hero_png(W, H), 2).await.unwrap();
        assert_eq!(res.layers.len(), 3);
        assert_eq!(fake.edit_calls.load(Ordering::SeqCst), 4);
    }

    #[tokio::test]
    async fn hero_peel_validates_alpha_key_and_raster_outputs() {
        let opaque_scene = base_png(W, H);
        let magenta = png(image::DynamicImage::ImageRgb8(image::RgbImage::from_pixel(
            W,
            H,
            image::Rgb([255, 0, 255]),
        )));
        let translucent_base = png(image::DynamicImage::ImageRgba8(image::RgbaImage::from_pixel(
            W,
            H,
            image::Rgba([70, 120, 200, 128]),
        )));
        let svg = b"<svg xmlns='http://www.w3.org/2000/svg' width='96' height='64'/>".to_vec();
        let cases: Vec<(&str, Vec<u8>, &str)> = vec![
            ("mid", opaque_scene, "no #FF00FF key"),
            ("mid", magenta.clone(), "empty after chroma keying"),
            ("sky_base", magenta, "contains #FF00FF"),
            ("sky_base", translucent_base, "fully opaque"),
            ("mid", svg, "not a raster image"),
            ("mid", Vec::new(), "no bytes"),
        ];
        for (bad_role, bytes, needle) in cases {
            let fake = FakeHeroDesigner::new(
                vec![Ok(plan_with(&["sky_base", "mid"]))],
                move |c| {
                    if c.role == bad_role {
                        FakeEdit::Bytes(bytes.clone())
                    } else {
                        FakeEdit::Correct { w: W, h: H }
                    }
                },
            );
            let err = peel_hero(&*fake, &hero_png(W, H), 2).await.unwrap_err();
            assert!(err.contains(needle), "expected \"{needle}\" in \"{err}\"");
            // Bounded retry: the bad layer was attempted exactly EDIT_ATTEMPTS times.
            assert!(fake.edit_calls.load(Ordering::SeqCst) <= 1 + EDIT_ATTEMPTS);
        }
    }

    #[tokio::test]
    async fn hero_peel_accepts_true_alpha_layers_via_shared_key_path() {
        let alpha_layer = png(image::DynamicImage::ImageRgba8(image::RgbaImage::from_fn(
            W,
            H,
            |x, _| {
                if x >= W / 2 {
                    image::Rgba([40, 140, 50, 255])
                } else {
                    image::Rgba([0, 0, 0, 0])
                }
            },
        )));
        let fake = FakeHeroDesigner::new(vec![Ok(plan_with(&["sky_base", "canopy_less_tree"]))], |_| {
            FakeEdit::Correct { w: W, h: H }
        });
        // Unknown role is rejected by the director validator before any edit.
        assert!(peel_hero(&*fake, &hero_png(W, H), 2).await.is_err());
        assert_eq!(fake.edit_calls.load(Ordering::SeqCst), 0);

        let fake = FakeHeroDesigner::new(vec![Ok(plan_with(&["sky_base", "tree"]))], move |c| {
            if c.role == "tree" {
                FakeEdit::Bytes(alpha_layer.clone())
            } else {
                FakeEdit::Correct { w: W, h: H }
            }
        });
        let res = peel_hero(&*fake, &hero_png(W, H), 2).await.unwrap();
        let tree = decode(&res.layers[1].bytes);
        assert_eq!(tree.get_pixel(0, 0)[3], 0);
        assert_eq!(tree.get_pixel(W - 1, H / 2).0, [40, 140, 50, 255]);
    }

    #[tokio::test]
    async fn hero_peel_director_repairs_once_then_fails_closed() {
        let fake = FakeHeroDesigner::new(
            vec![Ok(json!({ "layers": "nope" })), Ok(plan_with(&["sky_base", "mid"]))],
            |_| FakeEdit::Correct { w: W, h: H },
        );
        assert!(peel_hero(&*fake, &hero_png(W, H), 2).await.is_ok());
        assert_eq!(fake.director_calls.load(Ordering::SeqCst), 2);

        let fake = FakeHeroDesigner::new(
            vec![Err("rate limited".to_string()), Ok(plan_with(&["far"]))],
            |_| FakeEdit::Correct { w: W, h: H },
        );
        let err = peel_hero(&*fake, &hero_png(W, H), 2).await.unwrap_err();
        assert!(err.contains("no valid plan") && err.contains("sky_base"), "{err}");
        assert_eq!(fake.director_calls.load(Ordering::SeqCst), 2);
        assert_eq!(fake.edit_calls.load(Ordering::SeqCst), 0, "no edits without a valid plan");
    }

    #[tokio::test]
    async fn hero_peel_rejects_invalid_hero_input_before_any_call() {
        let fake = FakeHeroDesigner::new(vec![Ok(canonical_plan())], |_| FakeEdit::Correct {
            w: W,
            h: H,
        });
        for bad in [Vec::new(), b"not an image".to_vec(), hero_png(16, 16)] {
            assert!(peel_hero(&*fake, &bad, 2).await.is_err());
        }
        assert_eq!(fake.director_calls.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn auto_vision_provider_reports_provider_pinned_for_explicit_override() {
        for pinned in ["coreml", "qwen"] {
            let caps = AutoVisionProvider::from_env_with_override_for_test(Some(pinned))
                .capabilities();
            assert!(
                caps.provider_pinned,
                "expected provider_pinned=true for DOTWORK_VISION_PROVIDER={pinned}"
            );
        }
        for unpinned in [None, Some("hero"), Some("auto")] {
            let caps = AutoVisionProvider::from_env_with_override_for_test(unpinned)
                .capabilities();
            assert!(
                !caps.provider_pinned,
                "expected provider_pinned=false for DOTWORK_VISION_PROVIDER={unpinned:?}"
            );
        }
    }
}
