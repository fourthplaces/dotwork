//! Unified Export Pipeline built directly on `dotwork-export`, `FrameRenderer`, and `filmstrip`.
//!
//! Every export format falls out of two existing architectural seams:
//! - Data/Runtime exports (`.dotwork`, single-file offline Portable `.html` powered by `@dotwork/player`)
//! - Deterministic Rendered exports (`PNG`, `SVG Glyph`, `GIF`, `MOV`, `MP4`, `Sprite Sheet`)
//!   driven through `TimelineSampler` (`None`, `Native`, `Crossfade`, `PingPong`) + `FrameRenderer`.

use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::process::Command;

use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine as _;
use image::codecs::gif::{GifEncoder, Repeat};
use image::{Delay, DynamicImage, Frame, GenericImageView, ImageFormat, Rgba, RgbaImage};
use serde::{Deserialize, Serialize};

use crate::filmstrip::{stitch_contact_sheet, CapturedFrame};
use crate::observe::CapturePlan;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ExportFormat {
    Dotwork,
    PortableHtml,
    #[serde(rename = "pc", alias = "paperclip")]
    Paperclip,
    Png,
    SvgGlyph,
    Gif,
    Mov,
    Mp4,
    SpriteSheet,
}

impl ExportFormat {
    pub fn extension(self) -> &'static str {
        match self {
            ExportFormat::Dotwork => "dotwork",
            ExportFormat::PortableHtml => "html",
            ExportFormat::Paperclip => "pc",
            ExportFormat::Png | ExportFormat::SpriteSheet => "png",
            ExportFormat::SvgGlyph => "svg",
            ExportFormat::Gif => "gif",
            ExportFormat::Mov => "mov",
            ExportFormat::Mp4 => "mp4",
        }
    }

    pub fn mime_type(self) -> &'static str {
        match self {
            ExportFormat::Dotwork => "application/octet-stream",
            ExportFormat::PortableHtml => "text/html; charset=utf-8",
            ExportFormat::Paperclip => "text/plain; charset=utf-8",
            ExportFormat::Png | ExportFormat::SpriteSheet => "image/png",
            ExportFormat::SvgGlyph => "image/svg+xml",
            ExportFormat::Gif => "image/gif",
            ExportFormat::Mov => "video/quicktime",
            ExportFormat::Mp4 => "video/mp4",
        }
    }
}

/// Architectural loop strategy shared across GIF, MOV, MP4, and Sprite Sheet exports.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(tag = "mode", rename_all = "kebab-case")]
#[derive(Default)]
pub enum LoopMode {
    #[default]
    None,
    /// True mathematical periodic loop (`u_loop_period = duration_secs` passed to periodic shaders).
    Native,
    /// Pure-Rust tail-to-head eased blend (works immediately on any continuous generative shader).
    Crossfade {
        #[serde(default = "default_overlap_ratio")]
        overlap_ratio: f32,
    },
    /// Cosine-eased forward-backward boomerang (`0 -> T -> 0`).
    PingPong,
}

fn default_overlap_ratio() -> f32 {
    0.2
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TimelineSpec {
    #[serde(default = "default_duration")]
    pub duration_secs: f32,
    #[serde(default = "default_fps")]
    pub fps: u32,
    #[serde(default = "default_warmup")]
    pub warmup_secs: f32,
    #[serde(default)]
    pub loop_mode: LoopMode,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cue: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from_state: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to_state: Option<String>,
}

fn default_duration() -> f32 {
    3.0
}

fn default_fps() -> u32 {
    24
}

fn default_warmup() -> f32 {
    0.5
}

impl Default for TimelineSpec {
    fn default() -> Self {
        Self {
            duration_secs: default_duration(),
            fps: default_fps(),
            warmup_secs: default_warmup(),
            loop_mode: LoopMode::None,
            cue: None,
            from_state: None,
            to_state: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportRequest {
    pub format: ExportFormat,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub design_id: Option<String>,
    #[serde(default)]
    pub timeline: TimelineSpec,
    /// Max width in pixels for GIF / SpriteSheet / Glyph exports (0 = keep source width).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_width: Option<u32>,
    /// Include interactive public dial controls inside Portable HTML exports.
    #[serde(default = "default_true")]
    pub include_controls: bool,
    /// Optional luminance threshold (`0.0..=1.0`, default `0.5`) for SVG Glyph vector tracing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub glyph_threshold: Option<f32>,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportProgress {
    pub export_id: String,
    pub session_id: String,
    pub format: ExportFormat,
    pub phase: String,
    /// Normalized progress in `0.0..=1.0`.
    pub progress: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub completed_frames: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub total_frames: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub filename: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bytes: Option<usize>,
    pub message: String,
}

#[derive(Debug, Clone)]
pub struct ExportArtifact {
    pub filename: String,
    pub mime_type: String,
    pub format: ExportFormat,
    pub bytes: Vec<u8>,
    pub frame_count: usize,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub loop_mode: LoopMode,
}

/// Pure-math timeline plan computed from [`TimelineSpec`].
pub struct SampledTimeline {
    pub plan: CapturePlan,
    pub output_frames: usize,
    pub overlap_frames: usize,
    pub fps: u32,
    pub loop_mode: LoopMode,
}

/// Builds the exact deterministic [`CapturePlan`] for a [`TimelineSpec`] (including warmup offset,
/// crossfade tail frames, cosine turnaround for ping-pong, or `loop_period_secs` for native loops).
pub fn build_timeline_plan(spec: &TimelineSpec) -> SampledTimeline {
    let duration = spec.duration_secs.clamp(0.25, 20.0);
    let fps = spec.fps.clamp(6, 60);
    let warmup = spec.warmup_secs.clamp(0.0, 10.0);
    let output_frames = ((duration * fps as f32).round() as usize).clamp(4, 240);

    match spec.loop_mode {
        LoopMode::None => {
            let times: Vec<f32> = (0..output_frames)
                .map(|i| warmup + (i as f32) / (fps as f32))
                .collect();
            SampledTimeline {
                plan: CapturePlan::Filmstrip {
                    times,
                    cue: spec.cue.clone(),
                    from_state: spec.from_state.clone(),
                    to_state: spec.to_state.clone(),
                    loop_period_secs: None,
                    preview_patch: None,
                    pc_overrides: std::collections::BTreeMap::new(),
                },
                output_frames,
                overlap_frames: 0,
                fps,
                loop_mode: LoopMode::None,
            }
        }
        LoopMode::Native => {
            // Sample `0 .. duration` cleanly without duplicating `t = duration == t = 0`.
            let times: Vec<f32> = (0..output_frames)
                .map(|i| (i as f32) * duration / (output_frames as f32))
                .collect();
            SampledTimeline {
                plan: CapturePlan::Filmstrip {
                    times,
                    cue: spec.cue.clone(),
                    from_state: spec.from_state.clone(),
                    to_state: spec.to_state.clone(),
                    loop_period_secs: Some(duration),
                    preview_patch: None,
                    pc_overrides: std::collections::BTreeMap::new(),
                },
                output_frames,
                overlap_frames: 0,
                fps,
                loop_mode: LoopMode::Native,
            }
        }
        LoopMode::Crossfade { overlap_ratio } => {
            let ratio = overlap_ratio.clamp(0.08, 0.45);
            let overlap = ((output_frames as f32) * ratio)
                .round()
                .max(2.0)
                .min((output_frames / 2).max(1) as f32) as usize;
            let total = output_frames + overlap;
            let times: Vec<f32> = (0..total)
                .map(|i| warmup + (i as f32) / (fps as f32))
                .collect();
            SampledTimeline {
                plan: CapturePlan::Filmstrip {
                    times,
                    cue: spec.cue.clone(),
                    from_state: spec.from_state.clone(),
                    to_state: spec.to_state.clone(),
                    loop_period_secs: None,
                    preview_patch: None,
                    pc_overrides: std::collections::BTreeMap::new(),
                },
                output_frames,
                overlap_frames: overlap,
                fps,
                loop_mode: LoopMode::Crossfade {
                    overlap_ratio: ratio,
                },
            }
        }
        LoopMode::PingPong => {
            // Forward half uses cosine ease so velocity smoothly approaches 0 at both turnarounds.
            let half = (output_frames / 2).max(3);
            let half_dur = duration * 0.5;
            let times: Vec<f32> = (0..half)
                .map(|i| {
                    let u = (i as f32) / ((half - 1) as f32);
                    let eased = 0.5 * (1.0 - (std::f32::consts::PI * u).cos());
                    warmup + eased * half_dur
                })
                .collect();
            SampledTimeline {
                plan: CapturePlan::Filmstrip {
                    times,
                    cue: spec.cue.clone(),
                    from_state: spec.from_state.clone(),
                    to_state: spec.to_state.clone(),
                    loop_period_secs: None,
                    preview_patch: None,
                    pc_overrides: std::collections::BTreeMap::new(),
                },
                output_frames: half * 2 - 2,
                overlap_frames: 0,
                fps,
                loop_mode: LoopMode::PingPong,
            }
        }
    }
}

/// Decodes raw captured PNG frames, applies optional resize and [`LoopMode`] post-processing
/// (`Crossfade` smoothstep tail-to-head blend or `PingPong` mirror), returning ready RGBA frames.
pub fn finalize_loop_frames(
    raw_frames: &[CapturedFrame],
    sampled: &SampledTimeline,
    max_width: Option<u32>,
) -> Result<Vec<RgbaImage>, String> {
    if raw_frames.is_empty() {
        return Err("No frames were captured for export.".to_string());
    }

    let first = image::load_from_memory(&raw_frames[0].png_bytes)
        .map_err(|e| format!("decode frame 0: {e}"))?;
    let (src_w, src_h) = first.dimensions();
    if src_w == 0 || src_h == 0 {
        return Err("Captured frame has zero dimensions.".to_string());
    }

    // Ensure even dimensions (required by H.264/yuv420p video encoders!).
    let cap_w = max_width.filter(|&w| w > 0).map(|w| src_w.min(w)).unwrap_or(src_w);
    let target_w = ((cap_w / 2) * 2).max(2);
    let raw_h = ((src_h as f64) * (target_w as f64 / src_w as f64)).round() as u32;
    let target_h = ((raw_h / 2) * 2).max(2);

    let mut decoded: Vec<RgbaImage> = Vec::with_capacity(raw_frames.len());
    for (idx, f) in raw_frames.iter().enumerate() {
        let img = if idx == 0 {
            first.clone()
        } else {
            image::load_from_memory(&f.png_bytes)
                .map_err(|e| format!("decode frame {idx}: {e}"))?
        };
        let rgba = if img.width() == target_w && img.height() == target_h {
            img.to_rgba8()
        } else {
            img.resize_exact(target_w, target_h, image::imageops::FilterType::Triangle)
                .to_rgba8()
        };
        decoded.push(rgba);
    }

    match sampled.loop_mode {
        LoopMode::None | LoopMode::Native => Ok(decoded),
        LoopMode::Crossfade { .. } => {
            let n = sampled.output_frames.min(decoded.len());
            let k = sampled
                .overlap_frames
                .min(decoded.len().saturating_sub(n))
                .min(n);
            if k == 0 {
                return Ok(decoded.into_iter().take(n).collect());
            }
            let mut out: Vec<RgbaImage> = Vec::with_capacity(n);
            for i in 0..n {
                if i < k {
                    // Smoothstep weight: 0.0 at i=0 (exact match to tail frame F[N]) -> 1.0 at i=k
                    let t = (i as f32) / (k as f32);
                    let w = t * t * (3.0 - 2.0 * t);
                    out.push(blend_rgba(&decoded[n + i], &decoded[i], w));
                } else {
                    out.push(decoded[i].clone());
                }
            }
            Ok(out)
        }
        LoopMode::PingPong => {
            let mut out = decoded.clone();
            if decoded.len() > 2 {
                for frame in decoded[1..decoded.len() - 1].iter().rev() {
                    out.push(frame.clone());
                }
            }
            Ok(out)
        }
    }
}

fn blend_rgba(a: &RgbaImage, b: &RgbaImage, w_b: f32) -> RgbaImage {
    let w_b = w_b.clamp(0.0, 1.0);
    let w_a = 1.0 - w_b;
    let raw_a = a.as_raw();
    let resized_b;
    let raw_b = if a.dimensions() == b.dimensions() {
        b.as_raw()
    } else {
        resized_b = image::imageops::resize(
            b,
            a.width().max(1),
            a.height().max(1),
            image::imageops::FilterType::Triangle,
        );
        resized_b.as_raw()
    };
    let len = raw_a.len().min(raw_b.len());
    let mut out = vec![0u8; raw_a.len()];
    for i in 0..len {
        out[i] = ((raw_a[i] as f32) * w_a + (raw_b[i] as f32) * w_b)
            .round()
            .clamp(0.0, 255.0) as u8;
    }
    RgbaImage::from_raw(a.width(), a.height(), out).unwrap_or_else(|| a.clone())
}

/// Pure-Rust animated GIF encoder (infinite repeat, zero external dependencies).
pub fn encode_gif(frames: &[RgbaImage], fps: u32) -> Result<Vec<u8>, String> {
    if frames.is_empty() {
        return Err("Cannot encode GIF from zero frames.".to_string());
    }
    let delay_ms = (1000.0 / (fps.max(1) as f64)).round().max(16.0) as u32;
    let mut out = Vec::new();
    {
        let mut encoder = GifEncoder::new_with_speed(&mut out, 10);
        encoder
            .set_repeat(Repeat::Infinite)
            .map_err(|e| format!("gif repeat: {e}"))?;
        for rgba in frames {
            let frame = Frame::from_parts(
                rgba.clone(),
                0,
                0,
                Delay::from_numer_denom_ms(delay_ms, 1),
            );
            encoder
                .encode_frame(frame)
                .map_err(|e| format!("gif encode frame: {e}"))?;
        }
    }
    Ok(out)
}

fn find_ffmpeg() -> Option<PathBuf> {
    for candidate in ["ffmpeg", "/opt/homebrew/bin/ffmpeg", "/usr/local/bin/ffmpeg", "/usr/bin/ffmpeg"] {
        if Command::new(candidate)
            .arg("-version")
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .is_ok_and(|s| s.success())
        {
            return Some(PathBuf::from(candidate));
        }
    }
    None
}

/// Encodes a deterministic RGBA frame sequence into `.mov` (QuickTime H.264) or `.mp4` via `ffmpeg`.
pub fn encode_video(
    frames: &[RgbaImage],
    fps: u32,
    format: ExportFormat,
) -> Result<Vec<u8>, String> {
    if frames.is_empty() {
        return Err("Cannot encode video from zero frames.".to_string());
    }
    let ffmpeg = find_ffmpeg().ok_or_else(|| {
        "Video export (.mov / .mp4) requires `ffmpeg` on PATH (e.g. `brew install ffmpeg`). \
         GIF, PNG, SVG Glyph, Sprite Sheet, and Portable HTML work with zero external tools."
            .to_string()
    })?;

    let dir = tempfile::tempdir().map_err(|e| format!("tempdir: {e}"))?;
    for (idx, rgba) in frames.iter().enumerate() {
        let frame_path = dir.path().join(format!("frame_{idx:05}.png"));
        rgba.save_with_format(&frame_path, ImageFormat::Png)
            .map_err(|e| format!("write frame {idx}: {e}"))?;
    }

    let ext = format.extension();
    let out_path = dir.path().join(format!("output.{ext}"));
    let input_pattern = dir.path().join("frame_%05d.png");

    let status = Command::new(&ffmpeg)
        .args([
            "-y",
            "-framerate",
            &fps.max(1).to_string(),
            "-i",
            &input_pattern.to_string_lossy(),
            "-c:v",
            "libx264",
            "-pix_fmt",
            "yuv420p",
            "-crf",
            "17",
            "-movflags",
            "+faststart",
            &out_path.to_string_lossy(),
        ])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::piped())
        .output()
        .map_err(|e| format!("spawn ffmpeg: {e}"))?;

    if !status.status.success() {
        let stderr = String::from_utf8_lossy(&status.stderr);
        return Err(format!("ffmpeg failed: {}", stderr.trim()));
    }

    std::fs::read(&out_path).map_err(|e| format!("read encoded {ext}: {e}"))
}

/// Pure-Rust monochrome SVG Glyph generator: samples the frame onto a crisp icon grid (`64×64`),
/// merges horizontal runs into one clean `<path>` silhouette ready for icons/logomarks.
pub fn encode_svg_glyph(png_bytes: &[u8], threshold: f32) -> Result<(Vec<u8>, u32, u32), String> {
    let img = image::load_from_memory(png_bytes).map_err(|e| format!("decode glyph source: {e}"))?;
    let (src_w, src_h) = img.dimensions();
    let grid_w: u32 = 64;
    let grid_h: u32 = (((src_h as f64) * (grid_w as f64 / src_w.max(1) as f64))
        .round()
        .clamp(16.0, 96.0)) as u32;
    let small = img
        .resize_exact(grid_w, grid_h, image::imageops::FilterType::Triangle)
        .to_rgba8();

    let cut = (threshold.clamp(0.05, 0.95) * 255.0) as u8;
    let mut path_d = String::new();
    for y in 0..grid_h {
        let mut x = 0u32;
        while x < grid_w {
            let on = |px: &Rgba<u8>| -> bool {
                if px[3] < 40 {
                    return false;
                }
                let luma = ((px[0] as u32 * 54 + px[1] as u32 * 183 + px[2] as u32 * 19) / 256) as u8;
                luma >= cut
            };
            if on(small.get_pixel(x, y)) {
                let start = x;
                while x < grid_w && on(small.get_pixel(x, y)) {
                    x += 1;
                }
                let run = x - start;
                path_d.push_str(&format!("M{start} {y}h{run}v1h-{run}Z"));
            } else {
                x += 1;
            }
        }
    }

    let svg = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {grid_w} {grid_h}\" width=\"{}\" height=\"{}\" shape-rendering=\"crispEdges\">\n  <path fill=\"currentColor\" d=\"{path_d}\"/>\n</svg>\n",
        grid_w * 8,
        grid_h * 8
    );
    Ok((svg.into_bytes(), grid_w * 8, grid_h * 8))
}

fn find_player_dist_dir() -> Option<PathBuf> {
    if let Ok(dir) = std::env::var("DOTWORK_PLAYER_DIST_DIR") {
        let p = PathBuf::from(dir);
        if p.is_dir() {
            return Some(p);
        }
    }
    let candidate = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../player/dist");
    candidate.is_dir().then_some(candidate)
}

fn escape_inline_script_json(raw: &str) -> String {
    raw.replace('<', "\\u003c")
        .replace('\u{2028}', "\\u2028")
        .replace('\u{2029}', "\\u2029")
}

fn escape_inline_script_close(raw: &str) -> String {
    let bytes = raw.as_bytes();
    let mut out = String::with_capacity(raw.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes
            .get(i..i + 8)
            .is_some_and(|s| s.eq_ignore_ascii_case(b"</script"))
        {
            out.push_str("<\\/script");
            i += 8;
            continue;
        }
        let ch = raw[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

/// Builds a 100% self-contained single-file Portable `.html` page that runs the REAL
/// `@dotwork/player` (`<dotwork-canvas>`) completely offline via `file://` — zero duplicate
/// WebGL2 engine code, zero external network requests.
pub fn encode_portable_html(
    title: &str,
    bundle_json: &str,
    preview_png: Option<&[u8]>,
    include_controls: bool,
) -> Result<Vec<u8>, String> {
    let safe_title = dotwork_compiler::export::player::html_escape(title);
    let safe_bundle_json = escape_inline_script_json(bundle_json);

    let is_brushwork = bundle_json.contains("\"brushwork\"") && bundle_json.contains("\"runtimeClass\"");
    // Load the built standalone player + its WASM so the exported HTML runs offline anywhere.
    let player_assets = find_player_dist_dir().and_then(|dir| {
        let js_name = if is_brushwork && dir.join("dotwork-player.js").is_file() {
            "dotwork-player.js"
        } else {
            "dotwork-player-shader.js"
        };
        let wasm_name = if is_brushwork && dir.join("brushwork_wasm_bg.wasm").is_file() {
            "brushwork_wasm_bg.wasm"
        } else {
            "player_wasm_bg.wasm"
        };
        let js = std::fs::read_to_string(dir.join(js_name)).ok()?;
        let wasm = std::fs::read(dir.join(wasm_name)).ok()?;
        Some((js, wasm))
    });

    let poster_data_url = preview_png
        .map(|b| format!("data:image/png;base64,{}", B64.encode(b)))
        .unwrap_or_default();

    let (player_script, wasm_b64) = match player_assets {
        Some((js, wasm)) => (escape_inline_script_close(&js), B64.encode(wasm)),
        None => (String::new(), String::new()),
    };

    let controls_markup = if include_controls {
        r#"<div class="dw-hud">
      <span class="dw-hud-title"></span>
      <div class="dw-hud-actions">
        <button id="dw-play" type="button">Pause</button>
        <button id="dw-calm" type="button">Calm</button>
      </div>
    </div>"#
    } else {
        ""
    };

    let html = format!(
        r#"<!doctype html>
<html lang="en">
<head>
  <meta charset="utf-8" />
  <meta name="viewport" content="width=device-width, initial-scale=1" />
  <title>{safe_title} — Dotwork</title>
  <style>
    * {{ box-sizing: border-box; }}
    html, body {{
      margin: 0; padding: 0; width: 100%; height: 100%;
      background: #0b0c0f; color: #ecebe6;
      font-family: -apple-system, BlinkMacSystemFont, 'Inter', sans-serif;
      overflow: hidden;
    }}
    main {{ position: relative; width: 100%; height: 100%; display: flex; align-items: center; justify-content: center; }}
    dotwork-canvas {{ width: 100%; height: 100%; display: block; }}
    .dw-fallback {{ max-width: 100%; max-height: 100%; object-fit: contain; display: none; }}
    .dw-hud {{
      position: fixed; left: 16px; right: 16px; bottom: 16px;
      display: flex; align-items: center; justify-content: space-between;
      padding: 8px 12px; border-radius: 10px;
      background: rgba(15, 17, 22, 0.78); backdrop-filter: blur(20px);
      border: 1px solid rgba(236, 235, 230, 0.12);
      font-size: 12px; color: rgba(236, 235, 230, 0.82);
    }}
    .dw-hud-actions {{ display: flex; gap: 6px; }}
    .dw-hud button {{
      border: 1px solid rgba(236, 235, 230, 0.14); background: rgba(236, 235, 230, 0.06);
      color: #ecebe6; border-radius: 6px; padding: 4px 10px; font-size: 11.5px; cursor: pointer;
    }}
    .dw-hud button:hover {{ background: rgba(236, 235, 230, 0.14); }}
  </style>
</head>
<body>
  <main>
    <dotwork-canvas id="art" fit="contain" interactive></dotwork-canvas>
    <img id="fallback" class="dw-fallback" src="{poster_data_url}" alt="{safe_title}" />
    {controls_markup}
  </main>

  <script id="dotwork-bundle" type="application/json">{safe_bundle_json}</script>
  <script id="dotwork-wasm" type="text/plain">{wasm_b64}</script>
  <script>
    (function () {{
      const wasmB64 = (document.getElementById('dotwork-wasm')?.textContent || '').trim();
      const origFetch = window.fetch.bind(window);
      function b64ToBytes(b64) {{
        const bin = atob(b64);
        const bytes = new Uint8Array(bin.length);
        for (let i = 0; i < bin.length; i++) bytes[i] = bin.charCodeAt(i);
        return bytes;
      }}
      window.fetch = function (input, init) {{
        const url = typeof input === 'string' ? input : (input && input.url) || String(input);
        if (wasmB64 && url.includes('player_wasm_bg.wasm')) {{
          return Promise.resolve(new Response(b64ToBytes(wasmB64), {{
            status: 200,
            headers: {{ 'Content-Type': 'application/wasm' }}
          }}));
        }}
        return origFetch(input, init);
      }};
    }})();
  </script>
  <script type="module">{player_script}</script>
  <script type="module">
    const raw = document.getElementById('dotwork-bundle')?.textContent || '{{}}';
    const art = document.getElementById('art');
    const titleEl = document.querySelector('.dw-hud-title');
    if (titleEl) titleEl.textContent = {title_json};
    try {{
      const blob = new Blob([raw], {{ type: 'application/json' }});
      const url = URL.createObjectURL(blob);
      art.setAttribute('src', url);
    }} catch {{
      const fb = document.getElementById('fallback');
      if (fb && fb.getAttribute('src')) fb.style.display = 'block';
    }}
    let playing = true;
    let calm = false;
    document.getElementById('dw-play')?.addEventListener('click', (e) => {{
      playing = !playing;
      art.setAttribute('playing', String(playing));
      e.currentTarget.textContent = playing ? 'Pause' : 'Play';
    }});
    document.getElementById('dw-calm')?.addEventListener('click', (e) => {{
      calm = !calm;
      art.setAttribute('calm', calm ? 'true' : 'false');
      e.currentTarget.textContent = calm ? 'Motion' : 'Calm';
    }});
  </script>
</body>
</html>
"#,
        title_json = escape_inline_script_json(
            &serde_json::to_string(title).unwrap_or_else(|_| "\"Dotwork\"".to_string()),
        ),
    );

    Ok(html.into_bytes())
}

/// Encodes a sprite sheet PNG by reusing [`stitch_contact_sheet`] directly (zero duplicate stitching).
pub fn encode_sprite_sheet(frames: &[RgbaImage], max_tile_width: u32) -> Result<(Vec<u8>, u32, u32), String> {
    let mut captured = Vec::with_capacity(frames.len());
    for (idx, rgba) in frames.iter().enumerate() {
        let mut png = Vec::new();
        DynamicImage::ImageRgba8(rgba.clone())
            .write_to(&mut Cursor::new(&mut png), ImageFormat::Png)
            .map_err(|e| format!("encode sprite frame {idx}: {e}"))?;
        captured.push(CapturedFrame {
            label: format!("#{idx}"),
            png_bytes: png,
        });
    }
    let (sheet_png, metrics) = stitch_contact_sheet(&captured, max_tile_width)?;
    Ok((sheet_png, metrics.sheet_width, metrics.sheet_height))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn solid_png(w: u32, h: u32, rgb: [u8; 3]) -> Vec<u8> {
        let img = RgbaImage::from_pixel(w, h, Rgba([rgb[0], rgb[1], rgb[2], 255]));
        let mut out = Vec::new();
        DynamicImage::ImageRgba8(img)
            .write_to(&mut Cursor::new(&mut out), ImageFormat::Png)
            .unwrap();
        out
    }

    #[test]
    fn crossfade_loop_blends_seam_smoothly_and_encodes_gif() {
        let spec = TimelineSpec {
            duration_secs: 0.5,
            fps: 12,
            warmup_secs: 0.25,
            loop_mode: LoopMode::Crossfade { overlap_ratio: 0.35 },
            ..Default::default()
        };
        let sampled = build_timeline_plan(&spec);
        let CapturePlan::Filmstrip { ref times, .. } = sampled.plan else {
            panic!("expected filmstrip");
        };
        assert_eq!(times.len(), sampled.output_frames + sampled.overlap_frames);
        let raw: Vec<CapturedFrame> = times
            .iter()
            .enumerate()
            .map(|(i, t)| CapturedFrame {
                label: format!("t={t:.2}"),
                png_bytes: solid_png(64, 48, [(i as u8) * 20, 40, 120]),
            })
            .collect();

        let frames = finalize_loop_frames(&raw, &sampled, Some(64)).expect("finalize");
        assert_eq!(frames.len(), sampled.output_frames);
        // Frame 0 must match the first tail frame (F[N]) so Out[N-1] -> Out[0] has zero jump!
        assert_eq!(frames[0].get_pixel(0, 0)[0], (sampled.output_frames as u8) * 20);

        let gif_bytes = encode_gif(&frames, sampled.fps).expect("gif");
        assert!(gif_bytes.starts_with(b"GIF89a") || gif_bytes.starts_with(b"GIF87a"));
    }

    #[test]
    fn ping_pong_loop_mirrors_frames_and_svg_glyph_traces_path() {
        let spec = TimelineSpec {
            duration_secs: 1.0,
            fps: 10,
            warmup_secs: 0.0,
            loop_mode: LoopMode::PingPong,
            ..Default::default()
        };
        let sampled = build_timeline_plan(&spec);
        let CapturePlan::Filmstrip { ref times, .. } = sampled.plan else {
            panic!("expected filmstrip");
        };
        let raw: Vec<CapturedFrame> = times
            .iter()
            .enumerate()
            .map(|(i, _)| CapturedFrame {
                label: format!("{i}"),
                png_bytes: solid_png(64, 48, [(i as u8) * 40 + 30, 180, 200]),
            })
            .collect();
        let frames = finalize_loop_frames(&raw, &sampled, None).expect("pingpong");
        assert_eq!(frames.len(), times.len() * 2 - 2);
        assert_eq!(frames[1].get_pixel(0, 0), frames[frames.len() - 1].get_pixel(0, 0));

        let (svg, w, h) = encode_svg_glyph(&raw[2].png_bytes, 0.4).expect("svg glyph");
        let svg_str = String::from_utf8(svg).unwrap();
        assert!(svg_str.contains("<svg") && svg_str.contains("<path"));
        assert_eq!(w, 512);
        assert!(h > 0);
    }

    #[test]
    fn portable_html_embeds_bundle_and_player_offline() {
        let html = encode_portable_html("Currents", r#"{"format":"dotwork"}"#, None, true).expect("html");
        let text = String::from_utf8(html).unwrap();
        assert!(text.contains("<dotwork-canvas"));
        assert!(text.contains(r#"{"format":"dotwork"}"#));
        assert!(text.contains("Currents"));
    }

    #[test]
    fn portable_html_escapes_script_breakout_in_bundle_and_title() {
        let evil_title = "Art</SCRIPT><img src=x onerror=alert(1)>\u{2028}";
        let evil_bundle = r#"{"format":"dotwork","note":"</ScRiPt><script>alert(1)</script>"}"#;
        let html = encode_portable_html(evil_title, evil_bundle, None, true).expect("html");
        let text = String::from_utf8(html).unwrap();
        assert!(
            !text.to_ascii_lowercase().contains("</script><script>alert(1)"),
            "bundle JSON must not break out of <script>:\n{text}"
        );
        assert!(
            !text.to_ascii_lowercase().contains("</script><img"),
            "title JSON must not break out of <script>:\n{text}"
        );
        let scripts = text
            .split("<script id=\"dotwork-bundle\"")
            .nth(1)
            .expect("script blocks present");
        assert!(
            !scripts.contains('\u{2028}'),
            "U+2028 line separator must be escaped inside inline script"
        );
        assert!(scripts.contains(r#"\u2028"#));
        assert!(scripts.contains(r#"\u003c/ScRiPt>"#));
    }
}
