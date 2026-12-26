//! Truthful scoped AI refinement & preservation verification for Brushwork (`dotwork/brushwork`).
//!
//! When a user circles a region (`SelectionRef::region`) or selects a layer/entity
//! (`SelectionRef::layer_id` / `node_id` / `label`) on an existing candidate and requests a
//! refinement, ONLY the targeted subject/region is edited:
//! - Every unrelated layer retains its exact content-addressed PNG digest, depth, and sway.
//! - If a `NormalizedRegion` is provided, pixels outside the circled region are strictly preserved
//!   from the parent image so edits cannot bleed into unrelated scenery.
//! - Before a branched candidate is emitted, [`verify_scoped_edit_preservation`] asserts both
//!   digest-level immutability of locked layers and structural retention in the compiled `book.json`.

use image::{DynamicImage, GenericImageView, ImageFormat, Rgba, RgbaImage};
use std::io::Cursor;

use crate::exploration::protocol::{NormalizedRegion, SelectionRef};
use crate::vision::chroma_key_magenta_to_rgba;

use super::{encode_png, sanitize_pc_ident, to_pascal_case, BrushworkLayerRef};

/// Choose the single layer index targeted by `sel` in a sliced layer stack.
///
/// Priority:
/// 1. Exact or sanitized match on `sel.layer_id` or `sel.node_id`.
/// 2. Case-insensitive match on `sel.label` against `layer.label` or `layer.id`.
/// 3. Highest opaque-pixel overlap (`alpha > 128`) inside `sel.region` (preferring non-`sky_base`
///    layers when any foreground/midground layer overlaps; falling back to `sky_base` only when
///    nothing else occupies the circled area).
pub(super) fn select_target_layer(
    layers: &[(BrushworkLayerRef, Vec<u8>)],
    sel: &SelectionRef,
) -> Option<usize> {
    if layers.is_empty() {
        return None;
    }

    // 1. Exact or sanitized id match (`layer_id` or `node_id`).
    for key in [sel.layer_id.as_deref(), sel.node_id.as_deref()]
        .into_iter()
        .flatten()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let key_san = sanitize_pc_ident(key);
        if let Some(idx) = layers.iter().position(|(lr, _)| {
            let clean = sanitize_pc_ident(&lr.id);
            let actor_comp = format!("Actor{}", to_pascal_case(&clean));
            lr.id.eq_ignore_ascii_case(key)
                || clean.eq_ignore_ascii_case(&key_san)
                || actor_comp.eq_ignore_ascii_case(key)
        }) {
            return Some(idx);
        }
    }

    // 2. Label match (exact or substring, case-insensitive).
    if let Some(label) = sel.label.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        let lower = label.to_ascii_lowercase();
        if let Some(idx) = layers.iter().position(|(lr, _)| {
            lr.label.eq_ignore_ascii_case(label) || lr.id.eq_ignore_ascii_case(label)
        }) {
            return Some(idx);
        }
        if let Some(idx) = layers.iter().position(|(lr, _)| {
            lr.label.to_ascii_lowercase().contains(&lower)
                || lr.id.to_ascii_lowercase().contains(&lower)
        }) {
            return Some(idx);
        }
    }

    // 3. Spatial overlap inside circled NormalizedRegion.
    if let Some(region) = sel.region {
        let mut best_fg: Option<(usize, usize)> = None;
        let mut best_any: Option<(usize, usize)> = None;
        for (idx, (lr, bytes)) in layers.iter().enumerate() {
            let count = count_opaque_pixels_in_region(bytes, region);
            if count == 0 {
                continue;
            }
            let is_base = lr.id.starts_with("sky_base") || lr.id == "layer-backdrop" || idx == 0;
            if best_any.is_none_or(|(_, best)| count > best) {
                best_any = Some((idx, count));
            }
            if !is_base && best_fg.is_none_or(|(_, best)| count > best) {
                best_fg = Some((idx, count));
            }
        }
        if let Some((idx, _)) = best_fg.or(best_any) {
            return Some(idx);
        }
    }

    None
}

fn region_pixel_bounds(w: u32, h: u32, region: NormalizedRegion) -> (u32, u32, u32, u32) {
    let rx0 = region.x.clamp(0.0, 1.0);
    let ry0 = region.y.clamp(0.0, 1.0);
    let rx1 = (region.x + region.width.max(0.01)).clamp(0.0, 1.0);
    let ry1 = (region.y + region.height.max(0.01)).clamp(0.0, 1.0);
    let x0 = ((rx0 * w as f32).floor() as u32).min(w.saturating_sub(1));
    let y0 = ((ry0 * h as f32).floor() as u32).min(h.saturating_sub(1));
    let x1 = ((rx1 * w as f32).ceil() as u32).clamp(x0 + 1, w);
    let y1 = ((ry1 * h as f32).ceil() as u32).clamp(y0 + 1, h);
    (x0, y0, x1, y1)
}

fn count_opaque_pixels_in_region(png_bytes: &[u8], region: NormalizedRegion) -> usize {
    let Ok(img) = image::load_from_memory(png_bytes) else {
        return 0;
    };
    let rgba = img.to_rgba8();
    let (w, h) = rgba.dimensions();
    if w == 0 || h == 0 {
        return 0;
    }
    let (x0, y0, x1, y1) = region_pixel_bounds(w, h, region);
    let mut hits = 0usize;
    for y in y0..y1 {
        for x in x0..x1 {
            if rgba.get_pixel(x, y)[3] > 128 {
                hits += 1;
            }
        }
    }
    hits
}

/// Build a tightly scoped raster-edit instruction for a single layer or circled region.
pub(super) fn build_scoped_edit_prompt(
    target_label: &str,
    instruction: &str,
    region: Option<NormalizedRegion>,
    is_opaque_base: bool,
) -> String {
    let region_clause = match region {
        Some(r) => format!(
            " Focus strictly inside the normalized region x={:.2}..{:.2}, y={:.2}..{:.2}; keep everything outside that region completely unchanged.",
            r.x.clamp(0.0, 1.0),
            (r.x + r.width).clamp(0.0, 1.0),
            r.y.clamp(0.0, 1.0),
            (r.y + r.height).clamp(0.0, 1.0),
        ),
        None => String::new(),
    };
    if is_opaque_base {
        format!(
            "Edit ONLY \"{target_label}\" in the attached painting according to: {instruction}.{region_clause} \
             Preserve exact framing, perspective, lighting, painterly brushwork, and aspect ratio. Fully opaque output, no text, no borders."
        )
    } else {
        format!(
            "Edit ONLY the isolated layer \"{target_label}\" according to: {instruction}.{region_clause} \
             Keep the subject at the exact same position, scale, lighting, and painterly brushwork. \
             Keep all background pixels transparent (or flat pure magenta #FF00FF). Same aspect ratio, no text, no borders."
        )
    }
}

/// Finalize a scoped raster edit against its parent layer/illustration:
/// - Matches exact parent pixel dimensions.
/// - Runs chroma-key despill if a non-base layer came back on `#FF00FF` without alpha.
/// - If `region` is provided, strictly masks the edit to the circled region so pixels outside are
///   copied verbatim from `parent_png` (zero bleed into unrelated areas).
pub(super) fn composite_region_edit(
    parent_png: &[u8],
    edited_png: &[u8],
    region: Option<NormalizedRegion>,
    is_opaque_base: bool,
) -> Result<Vec<u8>, String> {
    let parent = image::load_from_memory(parent_png)
        .map_err(|e| format!("decode parent image: {e}"))?
        .to_rgba8();
    let (w, h) = parent.dimensions();

    let mut edited_dyn = image::load_from_memory(edited_png)
        .map_err(|e| format!("decode edited image: {e}"))?;
    if edited_dyn.dimensions() != (w, h) {
        edited_dyn = edited_dyn.resize_exact(w, h, image::imageops::FilterType::Lanczos3);
    }

    let edited = if !is_opaque_base {
        let rgba = edited_dyn.to_rgba8();
        let total = (w as usize) * (h as usize);
        let transparent = rgba.pixels().filter(|p| p[3] < 24).count();
        let has_magenta_key = rgba
            .pixels()
            .filter(|p| p[0] >= 200 && p[2] >= 200 && p[1] <= 80)
            .count()
            * 50
            >= total.max(1);
        if transparent * 50 < total.max(1) && has_magenta_key {
            let mut rgb_buf = Vec::new();
            DynamicImage::ImageRgb8(edited_dyn.to_rgb8())
                .write_to(&mut Cursor::new(&mut rgb_buf), ImageFormat::Png)
                .map_err(|e| format!("encode rgb for key: {e}"))?;
            let keyed = chroma_key_magenta_to_rgba(&rgb_buf, true)
                .map_err(|e| format!("scoped chroma key: {e}"))?;
            image::load_from_memory(&keyed)
                .map_err(|e| format!("decode keyed scoped edit: {e}"))?
                .to_rgba8()
        } else {
            rgba
        }
    } else {
        let mut rgba = edited_dyn.to_rgba8();
        for p in rgba.pixels_mut() {
            p[3] = 255;
        }
        rgba
    };

    let Some(region) = region else {
        return encode_png(&edited);
    };

    let (x0, y0, x1, y1) = region_pixel_bounds(w, h, region);
    let mut out = parent.clone();
    let feather = 2.0f32;
    for y in y0..y1 {
        let dy = ((y - y0).min(y1 - 1 - y) as f32 + 1.0).min(feather) / feather;
        for x in x0..x1 {
            let dx = ((x - x0).min(x1 - 1 - x) as f32 + 1.0).min(feather) / feather;
            let blend = dx.min(dy).clamp(0.0, 1.0);
            let p = parent.get_pixel(x, y);
            let e = edited.get_pixel(x, y);
            let mix = |a: u8, b: u8| -> u8 {
                (a as f32 * (1.0 - blend) + b as f32 * blend)
                    .round()
                    .clamp(0.0, 255.0) as u8
            };
            out.put_pixel(
                x,
                y,
                Rgba([mix(p[0], e[0]), mix(p[1], e[1]), mix(p[2], e[2]), mix(p[3], e[3])]),
            );
        }
    }
    encode_png(&out)
}

/// Deterministic offline scoped variation applied strictly to the target layer (and strictly
/// inside `region` when provided), preserving alpha and leaving all pixels outside `region`
/// byte-for-byte identical to `parent_png`.
pub(super) fn synthesize_local_scoped_edit(
    parent_png: &[u8],
    region: Option<NormalizedRegion>,
    slot: usize,
    tint: [f32; 3],
) -> Result<Vec<u8>, String> {
    let parent = image::load_from_memory(parent_png)
        .map_err(|e| format!("decode parent for local scoped edit: {e}"))?
        .to_rgba8();
    let (w, h) = parent.dimensions();
    let (x0, y0, x1, y1) = match region {
        Some(r) => region_pixel_bounds(w, h, r),
        None => (0, 0, w, h),
    };
    let mut out = parent.clone();
    let shift = 10.0 + (slot as f32) * 8.0;
    for y in y0..y1 {
        for x in x0..x1 {
            let px = parent.get_pixel(x, y);
            if px[3] <= 8 {
                continue;
            }
            let r = (px[0] as f32 * tint[0] + shift).clamp(0.0, 255.0) as u8;
            let g = (px[1] as f32 * tint[1] + shift * 0.4).clamp(0.0, 255.0) as u8;
            let b = (px[2] as f32 * tint[2] - shift * 0.3).clamp(0.0, 255.0) as u8;
            out.put_pixel(x, y, Rgba([r, g, b, px[3]]));
        }
    }
    encode_png(&out)
}

/// Alpha-composite a back-to-front layer stack into an updated study PNG preview so the candidate
/// thumbnail truthfully reflects the scoped layer edit.
pub(super) fn composite_layers_to_study(
    layers: &[(String, String, Vec<u8>, f32, f32)],
    fallback_study: &[u8],
) -> Result<Vec<u8>, String> {
    let mut base: Option<RgbaImage> = None;
    for (_, _, bytes, _, _) in layers {
        let Ok(img) = image::load_from_memory(bytes) else {
            continue;
        };
        let rgba = img.to_rgba8();
        match &mut base {
            None => {
                base = Some(rgba);
            }
            Some(dst) => {
                let (dw, dh) = dst.dimensions();
                let src = if rgba.dimensions() == (dw, dh) {
                    rgba
                } else {
                    DynamicImage::ImageRgba8(rgba)
                        .resize_exact(dw, dh, image::imageops::FilterType::Triangle)
                        .to_rgba8()
                };
                for y in 0..dh {
                    for x in 0..dw {
                        let s = src.get_pixel(x, y);
                        if s[3] == 0 {
                            continue;
                        }
                        let a = s[3] as f32 / 255.0;
                        let d = dst.get_pixel(x, y);
                        let out_r = (d[0] as f32 * (1.0 - a) + s[0] as f32 * a).round() as u8;
                        let out_g = (d[1] as f32 * (1.0 - a) + s[1] as f32 * a).round() as u8;
                        let out_b = (d[2] as f32 * (1.0 - a) + s[2] as f32 * a).round() as u8;
                        let out_a = (d[3] as f32 + s[3] as f32 * (1.0 - d[3] as f32 / 255.0))
                            .round()
                            .clamp(0.0, 255.0) as u8;
                        dst.put_pixel(x, y, Rgba([out_r, out_g, out_b, out_a]));
                    }
                }
            }
        }
    }
    match base {
        Some(img) => encode_png(&img),
        None => Ok(fallback_study.to_vec()),
    }
}

/// Pre-promotion preservation verifier for scoped Brushwork edits.
///
/// Guarantees:
/// 1. Layer count and ordering are unchanged.
/// 2. Every non-targeted (locked) layer preserves its exact content-addressed digest, `id`,
///    `depth_z`, and `sway`.
/// 3. Every locked layer remains represented in the compiled `book.json` (`entities` or `backplates`)
///    so unrelated artwork and motion survive intact.
pub(super) fn verify_scoped_edit_preservation(
    parent_layers: &[BrushworkLayerRef],
    next_layers: &[BrushworkLayerRef],
    target_idx: usize,
    book_json: &[u8],
) -> Result<(), String> {
    if parent_layers.len() != next_layers.len() {
        return Err(format!(
            "Scoped edit changed layer count ({} -> {}).",
            parent_layers.len(),
            next_layers.len()
        ));
    }
    let book: serde_json::Value = serde_json::from_slice(book_json)
        .map_err(|e| format!("Scoped edit produced invalid book.json: {e}"))?;
    let entities = book.get("entities").and_then(|v| v.as_object());
    let backplates = book.get("backplates").and_then(|v| v.as_array());

    for (idx, (prev, next)) in parent_layers.iter().zip(next_layers.iter()).enumerate() {
        if idx == target_idx {
            continue;
        }
        if prev.id != next.id {
            return Err(format!(
                "Locked layer[{idx}] id drifted: \"{}\" -> \"{}\".",
                prev.id, next.id
            ));
        }
        if prev.digest != next.digest {
            return Err(format!(
                "Locked layer \"{}\" artwork digest changed during scoped edit.",
                prev.id
            ));
        }
        if (prev.depth_z - next.depth_z).abs() > 1e-4 || (prev.sway - next.sway).abs() > 1e-4 {
            return Err(format!(
                "Locked layer \"{}\" depth/sway metadata drifted during scoped edit.",
                prev.id
            ));
        }
        let clean_id = sanitize_pc_ident(&prev.id);
        let in_entities = entities.is_some_and(|e| e.contains_key(&clean_id));
        let in_backplates = backplates.is_some_and(|bps| {
            bps.iter()
                .any(|bp| bp.get("id").and_then(|v| v.as_str()) == Some(clean_id.as_str()))
        });
        if !in_entities && !in_backplates {
            return Err(format!(
                "Locked layer \"{}\" (\"{}\") disappeared from compiled book.json.",
                prev.id, clean_id
            ));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn solid_rect_png(w: u32, h: u32, rect: (u32, u32, u32, u32), rgba: [u8; 4]) -> Vec<u8> {
        let mut img = RgbaImage::from_pixel(w, h, Rgba([0, 0, 0, 0]));
        for y in rect.1..rect.3 {
            for x in rect.0..rect.2 {
                img.put_pixel(x, y, Rgba(rgba));
            }
        }
        encode_png(&img).unwrap()
    }

    #[test]
    fn select_target_layer_matches_id_label_and_circled_region() {
        let sky = solid_rect_png(64, 64, (0, 0, 64, 64), [120, 160, 220, 255]);
        let house = solid_rect_png(64, 64, (4, 24, 24, 54), [180, 120, 90, 255]);
        let traveler = solid_rect_png(64, 64, (40, 20, 60, 58), [60, 90, 150, 255]);
        let layers = vec![
            (
                BrushworkLayerRef {
                    id: "sky_base_0".into(),
                    label: "Dusk sky".into(),
                    digest: "sha-sky".into(),
                    depth_z: -0.5,
                    sway: 0.0,
                },
                sky,
            ),
            (
                BrushworkLayerRef {
                    id: "mid_1".into(),
                    label: "Hillside cottage".into(),
                    digest: "sha-house".into(),
                    depth_z: 0.0,
                    sway: 0.0,
                },
                house,
            ),
            (
                BrushworkLayerRef {
                    id: "character_2".into(),
                    label: "Traveler".into(),
                    digest: "sha-char".into(),
                    depth_z: 0.5,
                    sway: 0.4,
                },
                traveler,
            ),
        ];

        // By layer_id
        assert_eq!(
            select_target_layer(
                &layers,
                &SelectionRef {
                    node_id: None,
                    layer_id: Some("mid_1".into()),
                    region: None,
                    label: None,
                    ..Default::default()
                }
            ),
            Some(1)
        );
        // By label
        assert_eq!(
            select_target_layer(
                &layers,
                &SelectionRef {
                    node_id: None,
                    layer_id: None,
                    region: None,
                    label: Some("traveler".into()),
                    ..Default::default()
                }
            ),
            Some(2)
        );
        // By circled region over the traveler (right side)
        assert_eq!(
            select_target_layer(
                &layers,
                &SelectionRef {
                    node_id: None,
                    layer_id: None,
                    region: Some(NormalizedRegion {
                        x: 0.6,
                        y: 0.3,
                        width: 0.35,
                        height: 0.6,
                    }),
                    label: None,
                    ..Default::default()
                }
            ),
            Some(2)
        );
        // By circled region over empty sky (top-center) -> falls back to sky_base_0
        assert_eq!(
            select_target_layer(
                &layers,
                &SelectionRef {
                    node_id: None,
                    layer_id: None,
                    region: Some(NormalizedRegion {
                        x: 0.35,
                        y: 0.02,
                        width: 0.2,
                        height: 0.15,
                    }),
                    label: None,
                    ..Default::default()
                }
            ),
            Some(0)
        );
    }

    #[test]
    fn composite_region_edit_preserves_pixels_outside_circled_region() {
        let parent = solid_rect_png(40, 40, (0, 0, 40, 40), [30, 60, 90, 255]);
        let edited = solid_rect_png(40, 40, (0, 0, 40, 40), [240, 20, 20, 255]);
        let region = NormalizedRegion {
            x: 0.25,
            y: 0.25,
            width: 0.5,
            height: 0.5,
        };
        let out_bytes = composite_region_edit(&parent, &edited, Some(region), true).unwrap();
        let out = image::load_from_memory(&out_bytes).unwrap().to_rgba8();
        // Outside region (2, 2) must be byte-exact to parent
        assert_eq!(out.get_pixel(2, 2).0, [30, 60, 90, 255]);
        // Center of region (20, 20) must equal edited
        assert_eq!(out.get_pixel(20, 20).0, [240, 20, 20, 255]);
    }

    #[test]
    fn verify_scoped_edit_preservation_rejects_locked_layer_drift() {
        let parent = vec![
            BrushworkLayerRef {
                id: "sky_base_0".into(),
                label: "Sky".into(),
                digest: "sha-sky".into(),
                depth_z: -0.4,
                sway: 0.0,
            },
            BrushworkLayerRef {
                id: "character_1".into(),
                label: "Traveler".into(),
                digest: "sha-char-v1".into(),
                depth_z: 0.4,
                sway: 0.5,
            },
        ];
        let mut next = parent.clone();
        next[1].digest = "sha-char-v2".into();
        let book_json = serde_json::to_vec(&serde_json::json!({
            "entities": { "character_1": {} },
            "backplates": [{ "id": "sky_base_0" }]
        }))
        .unwrap();
        assert!(verify_scoped_edit_preservation(&parent, &next, 1, &book_json).is_ok());

        // Tamper locked layer digest -> rejected
        let mut tampered = next.clone();
        tampered[0].digest = "sha-sky-mutated".into();
        let err = verify_scoped_edit_preservation(&parent, &tampered, 1, &book_json).unwrap_err();
        assert!(err.contains("digest changed"), "{err}");
    }
}
