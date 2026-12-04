//! Pure Rust animation contact-sheet stitcher and temporal motion-delta analyzer.
//!
//! Turns multi-frame PNG captures (time filmstrips, state transitions, driver sweeps) into a single
//! compact horizontal contact-sheet PNG plus quantitative motion metrics (`mean_delta`, `max_delta`,
//! per-step `deltas`) so frontier multimodal models can judge pacing, smoothness, and visual impact.

use std::io::Cursor;

use image::{DynamicImage, GenericImageView, ImageFormat, Rgba, RgbaImage};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone)]
pub struct CapturedFrame {
    pub label: String,
    pub png_bytes: Vec<u8>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MotionMetrics {
    pub frame_count: usize,
    pub tile_width: u32,
    pub tile_height: u32,
    pub sheet_width: u32,
    pub sheet_height: u32,
    /// Mean normalized RGBA delta across consecutive frames (`0.0` = static, `1.0` = full flip).
    pub mean_delta: f32,
    /// Peak frame-to-frame delta across the capture sequence.
    pub max_delta: f32,
    /// Per-transition delta (`deltas.len() == frame_count.saturating_sub(1)`).
    pub deltas: Vec<f32>,
    /// Labels corresponding to each tile left-to-right.
    pub labels: Vec<String>,
}

/// Stitches `frames` left-to-right into a single compact PNG contact sheet with hairline dividers
/// and a subtle progress bar along the bottom edge, returning `(png_bytes, MotionMetrics)`.
pub fn stitch_contact_sheet(
    frames: &[CapturedFrame],
    max_tile_width: u32,
) -> Result<(Vec<u8>, MotionMetrics), String> {
    if frames.is_empty() {
        return Err("Cannot build contact sheet from zero frames.".to_string());
    }

    let decoded: Vec<(String, DynamicImage)> = frames
        .iter()
        .map(|f| {
            let img = image::load_from_memory(&f.png_bytes)
                .map_err(|e| format!("decode frame \"{}\": {e}", f.label))?;
            Ok((f.label.clone(), img))
        })
        .collect::<Result<Vec<_>, String>>()?;

    let (src_w, src_h) = decoded[0].1.dimensions();
    if src_w == 0 || src_h == 0 {
        return Err("Captured frame has zero dimensions.".to_string());
    }

    let target_w = src_w.min(max_tile_width.max(64));
    let target_h = ((src_h as f64) * (target_w as f64 / src_w as f64))
        .round()
        .max(64.0) as u32;

    let tiles: Vec<RgbaImage> = decoded
        .iter()
        .map(|(_, img)| {
            if img.width() == target_w && img.height() == target_h {
                img.to_rgba8()
            } else {
                img.resize_exact(target_w, target_h, image::imageops::FilterType::Triangle)
                    .to_rgba8()
            }
        })
        .collect();

    // Compute quantitative frame-to-frame motion deltas.
    let mut deltas = Vec::with_capacity(tiles.len().saturating_sub(1));
    for pair in tiles.windows(2) {
        deltas.push(frame_delta(&pair[0], &pair[1]));
    }
    let mean_delta = if deltas.is_empty() {
        0.0
    } else {
        deltas.iter().sum::<f32>() / (deltas.len() as f32)
    };
    let max_delta = deltas.iter().copied().fold(0.0f32, f32::max);

    let gap: u32 = 4;
    let footer_h: u32 = 10;
    let n = tiles.len() as u32;
    let sheet_w = target_w * n + gap * n.saturating_sub(1);
    let sheet_h = target_h + footer_h;

    let bg = Rgba([11, 12, 15, 255]);
    let sep = Rgba([42, 45, 54, 255]);
    let bar_bg = Rgba([26, 28, 35, 255]);
    let bar_fg = Rgba([236, 235, 230, 220]);

    let mut canvas = RgbaImage::from_pixel(sheet_w, sheet_h, bg);

    for (idx, tile) in tiles.iter().enumerate() {
        let x0 = (idx as u32) * (target_w + gap);
        image::imageops::overlay(&mut canvas, tile, x0 as i64, 0);

        // Subtle divider between tiles
        if idx + 1 < tiles.len() {
            let sx = x0 + target_w + (gap / 2);
            for y in 0..target_h {
                if sx < sheet_w {
                    canvas.put_pixel(sx, y, sep);
                }
            }
        }

        // Subtle progress timeline bar at the bottom of each tile
        let progress = if tiles.len() <= 1 {
            1.0
        } else {
            (idx as f32) / ((tiles.len() - 1) as f32)
        };
        let fill_w = ((target_w as f32) * progress.clamp(0.06, 1.0)).round() as u32;
        for y in (target_h + 3)..(target_h + 7) {
            for x in 0..target_w {
                let px = if x < fill_w { bar_fg } else { bar_bg };
                canvas.put_pixel(x0 + x, y, px);
            }
        }
    }

    let mut png_out = Vec::new();
    DynamicImage::ImageRgba8(canvas)
        .write_to(&mut Cursor::new(&mut png_out), ImageFormat::Png)
        .map_err(|e| format!("encode contact sheet png: {e}"))?;

    let metrics = MotionMetrics {
        frame_count: tiles.len(),
        tile_width: target_w,
        tile_height: target_h,
        sheet_width: sheet_w,
        sheet_height: sheet_h,
        mean_delta: (mean_delta * 10_000.0).round() / 10_000.0,
        max_delta: (max_delta * 10_000.0).round() / 10_000.0,
        deltas: deltas
            .into_iter()
            .map(|d| (d * 10_000.0).round() / 10_000.0)
            .collect(),
        labels: decoded.into_iter().map(|(l, _)| l).collect(),
    };

    Ok((png_out, metrics))
}

fn frame_delta(a: &RgbaImage, b: &RgbaImage) -> f32 {
    let ba = a.as_raw();
    let bb = b.as_raw();
    let len = ba.len().min(bb.len());
    if len == 0 {
        return 0.0;
    }
    // Sample every 4th pixel for fast, accurate temporal energy measurement.
    let mut sum: u64 = 0;
    let mut count: u64 = 0;
    let mut i = 0usize;
    while i + 3 < len {
        sum += (ba[i] as i32 - bb[i] as i32).unsigned_abs() as u64;
        sum += (ba[i + 1] as i32 - bb[i + 1] as i32).unsigned_abs() as u64;
        sum += (ba[i + 2] as i32 - bb[i + 2] as i32).unsigned_abs() as u64;
        count += 3;
        i += 16;
    }
    if count == 0 {
        return 0.0;
    }
    (sum as f64 / (count as f64 * 255.0)) as f32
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
    fn stitches_filmstrip_and_measures_motion_delta() {
        let frames = vec![
            CapturedFrame { label: "t=0.0s".into(), png_bytes: solid_png(120, 80, [10, 10, 10]) },
            CapturedFrame { label: "t=0.5s".into(), png_bytes: solid_png(120, 80, [110, 110, 110]) },
            CapturedFrame { label: "t=1.0s".into(), png_bytes: solid_png(120, 80, [110, 110, 110]) },
        ];
        let (png, metrics) = stitch_contact_sheet(&frames, 320).expect("stitch");
        assert!(!png.is_empty());
        assert_eq!(metrics.frame_count, 3);
        assert_eq!(metrics.tile_width, 120);
        assert_eq!(metrics.sheet_width, 120 * 3 + 8);
        assert!(metrics.deltas[0] > 0.35);
        assert!(metrics.deltas[1] < 0.01);
        assert!(metrics.max_delta > 0.35);
    }
}
