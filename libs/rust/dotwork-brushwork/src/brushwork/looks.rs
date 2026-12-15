//! Single-source Brushwork look resolution and native capability gap analysis.
//!
//! Embeds the exact canonical `looks.json` table shared with `@dotwork/particle-shapes/src/styles.js`
//! so JS and Rust never maintain rival preset tables or contradictory knob defaults.

use std::collections::BTreeMap;
use std::sync::OnceLock;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use super::fields::{is_js_only_procedural_shape, is_native_procedural_shape};
use super::loader::{parse_hex_color, uncovered_image_backplates};
use super::{default_depth_params, default_paint_style_params};

const LOOKS_JSON: &str = include_str!("../../../../particle-shapes/src/looks.json");

#[derive(Debug, Deserialize)]
struct LooksCatalog {
    plain: Map<String, Value>,
    presets: BTreeMap<String, Map<String, Value>>,
}

fn catalog() -> &'static LooksCatalog {
    static CATALOG: OnceLock<LooksCatalog> = OnceLock::new();
    CATALOG.get_or_init(|| {
        serde_json::from_str::<LooksCatalog>(LOOKS_JSON)
            .expect("embedded libs/particle-shapes/src/looks.json must be valid JSON")
    })
}

/// Severity of a native GPU capability gap detected on a Brushwork `BookDocument`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum GapSeverity {
    /// Native GPU renderer cannot faithfully render this feature; export must declare `brushwork-js`.
    RequiredJs,
    /// Native 4-pass GPU painterly shader approximates this JS post-pass feature (still runnable on `brushwork-gpu`).
    Approximate,
}

/// One structured capability gap between a `BookDocument` and the pure-Rust native GPU renderer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum NativeGap {
    UncoveredBackplate {
        id: String,
        severity: GapSeverity,
    },
    UnsupportedShape {
        entity: String,
        form: String,
        shape: String,
        /// True when `@dotwork/particle-shapes` (`brushwork-js`) supports this shape natively;
        /// false for unknown/invalid shape names (which must fail closed at export time).
        #[serde(rename = "jsSupported")]
        js_supported: bool,
        severity: GapSeverity,
    },
    UnsupportedLookPreset {
        preset: String,
        severity: GapSeverity,
    },
    UnsupportedLookFeature {
        feature: String,
        detail: String,
        severity: GapSeverity,
    },
}

impl NativeGap {
    pub fn requires_js(&self) -> bool {
        matches!(
            self,
            Self::UncoveredBackplate { severity: GapSeverity::RequiredJs, .. }
                | Self::UnsupportedShape { severity: GapSeverity::RequiredJs, .. }
                | Self::UnsupportedLookPreset { severity: GapSeverity::RequiredJs, .. }
                | Self::UnsupportedLookFeature { severity: GapSeverity::RequiredJs, .. }
        )
    }

    pub fn is_invalid_shape(&self) -> bool {
        matches!(self, Self::UnsupportedShape { js_supported: false, .. })
    }

    pub fn is_js_only_shape(&self) -> bool {
        matches!(self, Self::UnsupportedShape { js_supported: true, .. })
    }
}

/// Canonical resolved look parameters ready for [`super::BrushworkEngine`].
#[derive(Debug, Clone)]
pub(super) struct ResolvedBookLook {
    pub(super) paint_style_params: [f32; 16],
    pub(super) depth_params: [f32; 4],
    pub(super) glow: f32,
    pub(super) ground_rgb: Option<[f32; 3]>,
    pub(super) wide_by: f32,
    pub(super) strength: f32,
    pub(super) vary: f32,
    pub(super) gaps: Vec<NativeGap>,
}

fn normalize_preset_name<'a>(cat: &'a LooksCatalog, raw: &str) -> Option<&'a str> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Some((k, _)) = cat.presets.get_key_value(trimmed) {
        return Some(k.as_str());
    }
    let lower = trimmed.to_ascii_lowercase();
    if lower == "watercolor" {
        if let Some((k, _)) = cat.presets.get_key_value("watercolour") {
            return Some(k.as_str());
        }
    }
    cat.presets.get_key_value(lower.as_str()).map(|(k, _)| k.as_str())
}

/// Parses a `#rgb`, `#rrggbb`, or `[r, g, b]` (`0..=255`) color value without ambiguous `<= 1.0` heuristics.
pub(super) fn parse_color_value(val: &Value) -> Option<[f32; 3]> {
    if let Some(hex) = val.as_str() {
        let clean = hex.trim().trim_start_matches('#');
        if clean.len() == 3 {
            let r = u8::from_str_radix(&clean[0..1], 16).ok()? * 17;
            let g = u8::from_str_radix(&clean[1..2], 16).ok()? * 17;
            let b = u8::from_str_radix(&clean[2..3], 16).ok()? * 17;
            return Some([f32::from(r) / 255.0, f32::from(g) / 255.0, f32::from(b) / 255.0]);
        }
        if clean.len() == 6 && u32::from_str_radix(clean, 16).is_ok() {
            return Some(parse_hex_color(hex));
        }
        return None;
    }
    if let Some(arr) = val.as_array().filter(|a| a.len() == 3) {
        let r = arr[0].as_f64().filter(|v| v.is_finite())? as f32;
        let g = arr[1].as_f64().filter(|v| v.is_finite())? as f32;
        let b = arr[2].as_f64().filter(|v| v.is_finite())? as f32;
        return Some([
            (r / 255.0).clamp(0.0, 1.0),
            (g / 255.0).clamp(0.0, 1.0),
            (b / 255.0).clamp(0.0, 1.0),
        ]);
    }
    None
}

fn num_from(map: &Map<String, Value>, key: &str) -> Option<f32> {
    map.get(key).and_then(|v| {
        if let Some(n) = v.as_f64().filter(|f| f.is_finite()) {
            Some(n as f32)
        } else {
            v.as_bool().map(|b| if b { 1.0 } else { 0.0 })
        }
    })
}

/// Resolves `book.look` against the canonical `looks.json` table shared with JS `styles.js`.
pub(super) fn resolve_book_look(look: Option<&Value>, transparent: bool) -> ResolvedBookLook {
    let mut style16 = default_paint_style_params(transparent);
    let default_depth = default_depth_params();
    let Some(look_val) = look.filter(|v| !v.is_null()) else {
        return ResolvedBookLook {
            paint_style_params: style16,
            depth_params: default_depth,
            glow: 0.18,
            ground_rgb: None,
            wide_by: 1.0,
            strength: 1.0,
            vary: 0.0,
            gaps: Vec::new(),
        };
    };

    let cat = catalog();
    let mut merged = cat.plain.clone();
    let mut gaps = Vec::new();
    let mut has_ground = false;
    let mut has_depth = false;
    let mut has_light = false;

    let raw_preset = match look_val {
        Value::String(s) => Some(s.as_str()),
        Value::Object(m) => m
            .get("preset")
            .or_else(|| m.get("style"))
            .and_then(Value::as_str),
        _ => None,
    };

    if let Some(raw) = raw_preset.map(str::trim).filter(|s| !s.is_empty()) {
        if let Some(canon) = normalize_preset_name(cat, raw) {
            if let Some(preset_map) = cat.presets.get(canon) {
                for (k, v) in preset_map {
                    if k == "ground" {
                        has_ground = true;
                    }
                    if matches!(k.as_str(), "darker" | "smaller" | "darkFrom" | "darkOver") {
                        has_depth = true;
                    }
                    merged.insert(k.clone(), v.clone());
                }
            }
        } else {
            gaps.push(NativeGap::UnsupportedLookPreset {
                preset: raw.to_string(),
                severity: GapSeverity::RequiredJs,
            });
        }
    }

    let mut explicit_bristle: Option<f32> = None;
    let mut explicit_matte: Option<f32> = None;
    let mut explicit_contrast: Option<f32> = None;

    if let Some(obj) = look_val.as_object() {
        if let Some(bg) = obj.get("bg").or_else(|| obj.get("ground")) {
            if parse_color_value(bg).is_some() {
                merged.insert("ground".to_string(), bg.clone());
                has_ground = true;
            }
        }
        for (k, v) in obj {
            match k.as_str() {
                "preset" | "style" | "bg" | "ground" => continue,
                "bristle" => {
                    if let Some(n) = v.as_f64().filter(|f| f.is_finite()) {
                        explicit_bristle = Some((n as f32).clamp(0.0, 1.5));
                    }
                }
                "matte" => {
                    if let Some(n) = v.as_f64().filter(|f| f.is_finite()) {
                        explicit_matte = Some((n as f32).clamp(0.0, 1.0));
                    }
                }
                "contrast" => {
                    if let Some(n) = v.as_f64().filter(|f| f.is_finite()) {
                        explicit_contrast = Some((n as f32).clamp(0.2, 2.5));
                    }
                }
                "saturation" => {
                    if let Some(n) = v.as_f64().filter(|f| f.is_finite()) {
                        merged.insert("vivid".to_string(), Value::from(n));
                    }
                }
                _ => {
                    if matches!(k.as_str(), "darker" | "smaller" | "darkFrom" | "darkOver") {
                        has_depth = true;
                    }
                    if matches!(k.as_str(), "lightX" | "lightY" | "lightHeight") {
                        has_light = true;
                    }
                    merged.insert(k.clone(), v.clone());
                }
            }
        }
    }

    let relief = num_from(&merged, "relief").unwrap_or(0.0).clamp(0.0, 2.0);
    let bristles = num_from(&merged, "bristles").unwrap_or(6.0).clamp(0.0, 24.0);
    let grain = num_from(&merged, "grain").unwrap_or(1.0).clamp(0.0, 1.5);
    let bristle = explicit_bristle
        .unwrap_or_else(|| ((bristles / 12.0).clamp(0.0, 1.5) * grain).clamp(0.0, 1.5));
    let paper = num_from(&merged, "paper").unwrap_or(0.0).clamp(0.0, 2.0);
    let matte = explicit_matte.unwrap_or(0.0);
    let saturation = num_from(&merged, "vivid").unwrap_or(1.0).clamp(0.0, 3.0);
    let contrast = explicit_contrast.unwrap_or(1.0);
    let glow = num_from(&merged, "glow").unwrap_or(0.0).clamp(0.0, 3.0);
    let wide_by = num_from(&merged, "wideBy").unwrap_or(1.0).clamp(0.1, 8.0);
    let strength = num_from(&merged, "strength").unwrap_or(1.0).clamp(0.0, 2.0);
    let vary = num_from(&merged, "vary").unwrap_or(0.0).clamp(0.0, 2.0);

    style16[0] = relief;
    style16[1] = bristle;
    style16[2] = paper;
    style16[3] = matte;
    style16[6] = saturation;
    style16[7] = contrast;
    if has_light {
        if let Some(lx) = num_from(&merged, "lightX") {
            style16[8] = lx.clamp(-3.0, 3.0);
        }
        if let Some(ly) = num_from(&merged, "lightY") {
            style16[9] = ly.clamp(-3.0, 3.0);
        }
        if let Some(lh) = num_from(&merged, "lightHeight") {
            style16[10] = lh.clamp(0.1, 3.0);
        }
    }

    let depth_params = if has_depth {
        [
            num_from(&merged, "darker").unwrap_or(0.0).clamp(0.0, 1.0),
            num_from(&merged, "smaller").unwrap_or(0.0).clamp(0.0, 1.0),
            num_from(&merged, "darkFrom").unwrap_or(-1.1).clamp(-10.0, 10.0),
            num_from(&merged, "darkOver").unwrap_or(3.5).clamp(0.05, 20.0),
        ]
    } else {
        default_depth
    };

    let ground_rgb = if has_ground {
        merged.get("ground").and_then(parse_color_value)
    } else {
        None
    };

    // Report every look feature the native 4-pass GPU pipeline cannot reproduce faithfully.
    let mark = merged.get("mark").and_then(Value::as_str).unwrap_or("stroke");
    if !matches!(mark, "stroke" | "brush") {
        gaps.push(NativeGap::UnsupportedLookFeature {
            feature: "mark".to_string(),
            detail: mark.to_string(),
            severity: GapSeverity::RequiredJs,
        });
    }
    let blend = merged.get("blend").and_then(Value::as_str).unwrap_or("paint");
    if blend != "paint" {
        gaps.push(NativeGap::UnsupportedLookFeature {
            feature: "blend".to_string(),
            detail: blend.to_string(),
            severity: GapSeverity::RequiredJs,
        });
    }
    for key in ["tone", "rainbow", "twinkle", "snap", "outlines"] {
        let v = num_from(&merged, key).unwrap_or(0.0);
        if v > 0.0 {
            gaps.push(NativeGap::UnsupportedLookFeature {
                feature: key.to_string(),
                detail: format!("{v:.2}"),
                severity: GapSeverity::RequiredJs,
            });
        }
    }
    for key in ["trail", "painterly", "accumulate", "framed", "pigmentMix"] {
        let v = num_from(&merged, key).unwrap_or(0.0);
        if v > 0.0 {
            gaps.push(NativeGap::UnsupportedLookFeature {
                feature: key.to_string(),
                detail: format!("{v:.2}"),
                severity: GapSeverity::Approximate,
            });
        }
    }

    ResolvedBookLook {
        paint_style_params: style16,
        depth_params,
        glow,
        ground_rgb,
        wide_by,
        strength,
        vary,
        gaps,
    }
}

/// Inspects a Brushwork `BookDocument` JSON value and returns every native GPU capability gap:
/// - visible image-only `Backplate`s lacking a painted hold in every scene;
/// - procedural shapes not implemented in native Rust (`earth`, `maple`, `curve`, `surface`, or invalid);
/// - `book.look` presets or knobs requiring `brushwork-js` (or approximated by native GPU).
pub fn native_gaps<'a>(
    book: &Value,
    resolve_asset: impl Fn(&str) -> Option<&'a [u8]>,
) -> Vec<NativeGap> {
    let mut gaps = Vec::new();

    for id in uncovered_image_backplates(book, resolve_asset) {
        gaps.push(NativeGap::UncoveredBackplate {
            id,
            severity: GapSeverity::RequiredJs,
        });
    }

    if let Some(entities) = book.get("entities").and_then(Value::as_object) {
        for (eid, ent) in entities {
            let Some(forms) = ent.get("forms").and_then(Value::as_object) else {
                continue;
            };
            for (fid, form) in forms {
                let Some(shape) = form
                    .get("painting")
                    .and_then(Value::as_object)
                    .and_then(|p| p.get("shape"))
                    .and_then(Value::as_str)
                else {
                    continue;
                };
                if !is_native_procedural_shape(shape) {
                    gaps.push(NativeGap::UnsupportedShape {
                        entity: eid.clone(),
                        form: fid.clone(),
                        shape: shape.to_string(),
                        js_supported: is_js_only_procedural_shape(shape),
                        severity: GapSeverity::RequiredJs,
                    });
                }
            }
        }
    }

    let transparent = book.get("transparent").and_then(Value::as_bool).unwrap_or(false);
    let resolved = resolve_book_look(book.get("look"), transparent);
    gaps.extend(resolved.gaps);
    gaps
}
