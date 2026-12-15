//! Canonical Brushwork native `PaintStyle` resolution and complete `native_gaps` graph check.
//!
//! Legacy 32-preset JS filter tables (`looks.json` / `STYLES`) have been retired from Dotwork.
//! A Brushwork `Book` styles its paint surface directly via concrete native `PaintStyle` properties
//! (`ground`, `relief`, `bristle`/`bristles`/`grain`, `paper`, `matte`, `glow`, `saturation`/`vivid`,
//! `contrast`, `lightX`/`lightY`/`lightHeight`, `darker`/`smaller`/`darkFrom`/`darkOver`, `wideBy`,
//! `strength`, `vary`) overlaid onto ONE canonical default table.
//!
//! Any legacy preset string, JS-only filter knob, uncovered image backplate, inline `hold.is`,
//! shorthand/missing entity, dangling painting, unknown flow op, or non-native procedural shape is
//! reported honestly by [`native_gaps`] so exports never claim `brushwork-gpu` for blank or
//! visually divergent books.

use serde::Serialize;
use serde_json::{Map, Value};

use super::fields::{is_js_only_procedural_shape, is_native_procedural_shape, FlowOp};
use super::loader::{parse_hex_color, uncovered_image_backplates};
use super::{default_depth_params, default_paint_style_params, DEFAULT_GLOW};

/// One structured capability gap between a `BookDocument` and the pure-Rust native GPU renderer.
///
/// Every variant represents a genuine native capability gap (no `Approximate` loophole): when
/// [`native_gaps`] returns empty, the native GPU engine renders the book faithfully; when non-empty,
/// export must either refuse (invalid shape) or declare `brushwork-js`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum NativeGap {
    UncoveredBackplate {
        id: String,
    },
    UnsupportedShape {
        entity: String,
        form: String,
        shape: String,
        /// True when `@dotwork/particle-shapes` (`brushwork-js`) supports this shape natively;
        /// false for unknown/invalid shape names (which must fail closed at export time).
        #[serde(rename = "jsSupported")]
        js_supported: bool,
    },
    UnsupportedEntity {
        entity: String,
        reason: String,
    },
    MissingPainting {
        entity: String,
        form: String,
        painting: String,
    },
    UnsupportedFlowOp {
        entity: String,
        form: String,
        op: String,
    },
    UnsupportedHoldFeature {
        scene: String,
        hold: String,
        feature: String,
    },
    UnsupportedLookPreset {
        preset: String,
    },
    UnsupportedLookFeature {
        feature: String,
        detail: String,
    },
}

impl NativeGap {
    pub fn is_invalid_shape(&self) -> bool {
        matches!(self, Self::UnsupportedShape { js_supported: false, .. })
    }

    pub fn is_js_only_shape(&self) -> bool {
        matches!(self, Self::UnsupportedShape { js_supported: true, .. })
    }
}

/// Canonical resolved native paint surface parameters ready for [`super::BrushworkEngine`].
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

fn num_val(v: &Value) -> Option<f32> {
    if let Some(n) = v.as_f64().filter(|f| f.is_finite()) {
        Some(n as f32)
    } else {
        v.as_bool().map(|b| if b { 1.0 } else { 0.0 })
    }
}

fn num_from(map: &Map<String, Value>, key: &str) -> Option<f32> {
    map.get(key).and_then(num_val)
}

/// Resolves concrete native `PaintStyle` properties from `book.look` (or `book.style`) onto ONE
/// canonical defaults table — setting one knob never resets untouched native surface defaults.
pub(super) fn resolve_book_look(look: Option<&Value>, transparent: bool) -> ResolvedBookLook {
    let mut style16 = default_paint_style_params(transparent);
    let mut depth_params = default_depth_params();
    let mut glow = DEFAULT_GLOW;
    let mut ground_rgb: Option<[f32; 3]> = None;
    let mut wide_by = 1.0_f32;
    let mut strength = 1.0_f32;
    let mut vary = 0.0_f32;
    let mut gaps = Vec::new();

    let Some(look_val) = look.filter(|v| !v.is_null()) else {
        return ResolvedBookLook {
            paint_style_params: style16,
            depth_params,
            glow,
            ground_rgb,
            wide_by,
            strength,
            vary,
            gaps,
        };
    };

    // Legacy string preset names (`"watercolour"`, `"oil framed"`, etc.) are retired in core native
    // Brushwork; only bare `"painted"` / `"brushed"` map directly to the native brushstroke shader.
    let raw_preset = match look_val {
        Value::String(s) => Some(s.as_str()),
        Value::Object(m) => m
            .get("preset")
            .or_else(|| m.get("style"))
            .and_then(Value::as_str),
        _ => None,
    };
    if let Some(raw) = raw_preset.map(str::trim).filter(|s| !s.is_empty()) {
        let lower = raw.to_ascii_lowercase();
        if !matches!(lower.as_str(), "painted" | "brushed") {
            gaps.push(NativeGap::UnsupportedLookPreset {
                preset: raw.to_string(),
            });
        }
    }

    if let Some(obj) = look_val.as_object() {
        if let Some(bg) = obj.get("bg").or_else(|| obj.get("ground")) {
            if let Some(rgb) = parse_color_value(bg) {
                ground_rgb = Some(rgb);
            }
        }
        if let Some(v) = num_from(obj, "relief") {
            style16[0] = v.clamp(0.0, 2.0);
        }
        // Bristle intensity: explicit `bristle` wins; otherwise derive from `bristles`/`grain` only
        // when at least one is explicitly specified so untouched defaults stay intact.
        if let Some(v) = num_from(obj, "bristle") {
            style16[1] = v.clamp(0.0, 1.5);
        } else if obj.contains_key("bristles") || obj.contains_key("grain") {
            let bristles = num_from(obj, "bristles").unwrap_or(6.0).clamp(0.0, 24.0);
            let grain = num_from(obj, "grain").unwrap_or(1.0).clamp(0.0, 1.5);
            style16[1] = ((bristles / 12.0).clamp(0.0, 1.5) * grain).clamp(0.0, 1.5);
        }
        if let Some(v) = num_from(obj, "paper") {
            style16[2] = v.clamp(0.0, 2.0);
        }
        if let Some(v) = num_from(obj, "matte") {
            style16[3] = v.clamp(0.0, 1.0);
        }
        if let Some(v) = num_from(obj, "saturation").or_else(|| num_from(obj, "vivid")) {
            style16[6] = v.clamp(0.0, 2.0);
        }
        if let Some(v) = num_from(obj, "contrast") {
            style16[7] = v.clamp(0.5, 2.0);
        }
        if let Some(lx) = num_from(obj, "lightX") {
            style16[8] = lx.clamp(-3.0, 3.0);
        }
        if let Some(ly) = num_from(obj, "lightY") {
            style16[9] = ly.clamp(-3.0, 3.0);
        }
        if let Some(lh) = num_from(obj, "lightHeight") {
            style16[10] = lh.clamp(0.1, 3.0);
        }
        if let Some(v) = num_from(obj, "glow") {
            glow = v.clamp(0.0, 1.5);
        }
        if let Some(v) = num_from(obj, "wideBy") {
            wide_by = v.clamp(0.1, 8.0);
        }
        if let Some(v) = num_from(obj, "strength") {
            strength = v.clamp(0.0, 2.0);
        }
        if let Some(v) = num_from(obj, "vary") {
            vary = v.clamp(0.0, 2.0);
        }
        if let Some(v) = num_from(obj, "darker") {
            depth_params[0] = v.clamp(0.0, 1.0);
        }
        if let Some(v) = num_from(obj, "smaller") {
            depth_params[1] = v.clamp(0.0, 1.0);
        }
        if let Some(v) = num_from(obj, "darkFrom") {
            depth_params[2] = v.clamp(-10.0, 10.0);
        }
        if let Some(v) = num_from(obj, "darkOver") {
            depth_params[3] = v.clamp(0.05, 20.0);
        }

        // Report every legacy JS-only filter feature honestly (zero `Approximate` loopholes).
        if let Some(mark) = obj.get("mark").and_then(Value::as_str) {
            if !matches!(mark, "stroke" | "brush") {
                gaps.push(NativeGap::UnsupportedLookFeature {
                    feature: "mark".to_string(),
                    detail: mark.to_string(),
                });
            }
        }
        if let Some(blend) = obj.get("blend").and_then(Value::as_str) {
            if blend != "paint" {
                gaps.push(NativeGap::UnsupportedLookFeature {
                    feature: "blend".to_string(),
                    detail: blend.to_string(),
                });
            }
        }
        for key in [
            "tone",
            "rainbow",
            "twinkle",
            "snap",
            "outlines",
            "trail",
            "painterly",
            "accumulate",
            "framed",
            "pigmentMix",
            "depthBrush",
            "flowOrient",
        ] {
            if let Some(v) = num_from(obj, key) {
                if v > 0.0 {
                    gaps.push(NativeGap::UnsupportedLookFeature {
                        feature: key.to_string(),
                        detail: format!("{v:.2}"),
                    });
                }
            }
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

/// Inspects a Brushwork `BookDocument` JSON value across its full graph and returns every native
/// GPU capability gap:
/// - visible image-only `Backplate`s lacking a painted hold in every scene;
/// - shorthand entities without `forms` (which Rust would otherwise drop as 0 dots);
/// - procedural shapes not implemented in native Rust (`earth`, `maple`, `curve`, `surface`, or invalid);
/// - dangling painting references or missing `.dwpt` asset blobs;
/// - unknown `flows` ops that `FlowOp::decode` would silently drop;
/// - recursive scene holds using `hold.is`, referencing missing/formless entities, or authoring
///   JS-only hold fields (`stretch`, `through`, `faces`, `paintFrom`);
/// - legacy `book.look` preset strings or JS-only filter knobs (`mark`, `blend`, `framed`, `trail`,
///   `accumulate`, `painterly`, `tone`, `rainbow`, `twinkle`, `snap`, `outlines`, etc.).
pub fn native_gaps<'a>(
    book: &Value,
    resolve_asset: impl Fn(&str) -> Option<&'a [u8]>,
) -> Vec<NativeGap> {
    let mut gaps = Vec::new();

    for id in uncovered_image_backplates(book, &resolve_asset) {
        gaps.push(NativeGap::UncoveredBackplate { id });
    }

    let paintings = book.get("paintings").and_then(Value::as_object);
    let entities = book.get("entities").and_then(Value::as_object);

    if let Some(entities) = entities {
        for (eid, ent) in entities {
            let Some(e_obj) = ent.as_object() else { continue };
            let forms = e_obj.get("forms").and_then(Value::as_object);
            let is_thread = e_obj.get("thread").is_some();
            if forms.map_or(true, |m| m.is_empty()) {
                if let Some(shape) = e_obj
                    .get("shape")
                    .or_else(|| e_obj.get("kind"))
                    .and_then(Value::as_str)
                {
                    if !is_native_procedural_shape(shape) {
                        gaps.push(NativeGap::UnsupportedShape {
                            entity: eid.clone(),
                            form: "main".to_string(),
                            shape: shape.to_string(),
                            js_supported: is_js_only_procedural_shape(shape),
                        });
                    }
                }
                if !is_thread {
                    gaps.push(NativeGap::UnsupportedEntity {
                        entity: eid.clone(),
                        reason: "shorthand entity without lowered `forms` map".to_string(),
                    });
                }
                continue;
            }
            for (fid, form) in forms.unwrap() {
                let Some(f_obj) = form.as_object() else { continue };
                if let Some(painting) = f_obj.get("painting") {
                    if let Some(p_name) = painting.as_str() {
                        match paintings.and_then(|m| m.get(p_name)) {
                            None => {
                                gaps.push(NativeGap::MissingPainting {
                                    entity: eid.clone(),
                                    form: fid.clone(),
                                    painting: p_name.to_string(),
                                });
                            }
                            Some(p_val) => {
                                if let Some(asset_key) = crate::dwpt::dwpt_ref_asset(p_val) {
                                    if resolve_asset(asset_key).is_none() {
                                        gaps.push(NativeGap::MissingPainting {
                                            entity: eid.clone(),
                                            form: fid.clone(),
                                            painting: format!("{p_name} (asset {asset_key})"),
                                        });
                                    }
                                }
                            }
                        }
                    } else if let Some(shape) = painting
                        .as_object()
                        .and_then(|p| p.get("shape"))
                        .and_then(Value::as_str)
                    {
                        if !is_native_procedural_shape(shape) {
                            gaps.push(NativeGap::UnsupportedShape {
                                entity: eid.clone(),
                                form: fid.clone(),
                                shape: shape.to_string(),
                                js_supported: is_js_only_procedural_shape(shape),
                            });
                        }
                    }
                }
                // Check unknown flow ops so nothing is silently dropped by `FlowOp::decode`.
                if let Some(flows) = f_obj
                    .get("flows")
                    .or_else(|| e_obj.get("flows"))
                    .and_then(Value::as_array)
                {
                    for flow in flows {
                        if let Some(fmap) = flow.as_object() {
                            if FlowOp::decode(fmap).is_none() {
                                let op = fmap
                                    .get("kind")
                                    .or_else(|| fmap.get("op"))
                                    .and_then(Value::as_str)
                                    .unwrap_or("unknown")
                                    .to_string();
                                gaps.push(NativeGap::UnsupportedFlowOp {
                                    entity: eid.clone(),
                                    form: fid.clone(),
                                    op,
                                });
                            }
                        }
                    }
                }
            }
        }
    }

    // Walk every scene's hold tree recursively to catch inline `hold.is`, missing entity refs, and
    // unsupported JS-only hold fields.
    fn scan_holds(
        scene_name: &str,
        holds: &Map<String, Value>,
        entities: Option<&Map<String, Value>>,
        gaps: &mut Vec<NativeGap>,
    ) {
        for (hid, hval) in holds {
            let Some(h_obj) = hval.as_object() else { continue };
            let is_hidden = h_obj.get("visible").and_then(Value::as_bool) == Some(false)
                || h_obj.get("alpha").and_then(Value::as_f64).is_some_and(|a| a <= 0.0);
            if is_hidden {
                continue;
            }
            if h_obj.get("is").is_some_and(|v| !v.is_null()) {
                gaps.push(NativeGap::UnsupportedHoldFeature {
                    scene: scene_name.to_string(),
                    hold: hid.clone(),
                    feature: "is".to_string(),
                });
            } else {
                let target_ent = h_obj.get("of").and_then(Value::as_str).unwrap_or(hid.as_str());
                let exists = entities
                    .and_then(|m| m.get(target_ent))
                    .and_then(Value::as_object)
                    .is_some();
                if !exists {
                    gaps.push(NativeGap::UnsupportedEntity {
                        entity: target_ent.to_string(),
                        reason: format!("hold `{hid}` in scene `{scene_name}` references missing entity"),
                    });
                }
            }
            for feat in ["stretch", "through", "faces", "paintFrom"] {
                if h_obj.get(feat).is_some_and(|v| !v.is_null()) {
                    gaps.push(NativeGap::UnsupportedHoldFeature {
                        scene: scene_name.to_string(),
                        hold: hid.clone(),
                        feature: feat.to_string(),
                    });
                }
            }
            if let Some(children) = h_obj.get("children").and_then(Value::as_object) {
                scan_holds(scene_name, children, entities, gaps);
            }
        }
    }

    if let Some(scenes) = book.get("scenes").and_then(Value::as_array) {
        for (idx, sc) in scenes.iter().enumerate() {
            let Some(sc_obj) = sc.as_object() else { continue };
            let sc_name = sc_obj
                .get("name")
                .and_then(Value::as_str)
                .map(str::to_string)
                .unwrap_or_else(|| format!("scene-{idx}"));
            if let Some(holds) = sc_obj.get("holds").and_then(Value::as_object) {
                scan_holds(&sc_name, holds, entities, &mut gaps);
            }
        }
    }

    let transparent = book.get("transparent").and_then(Value::as_bool).unwrap_or(false);
    let resolved = resolve_book_look(book.get("look").or_else(|| book.get("style")), transparent);
    gaps.extend(resolved.gaps);
    gaps
}
