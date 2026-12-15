//! Canonical Brushwork native `PaintStyle` resolution and strict allowlist `native_gaps` check.
//!
//! Legacy 32-preset JS filter tables (`looks.json` / `STYLES`) have been retired from Dotwork.
//! A Brushwork `Book` styles its paint surface directly via concrete `Book { style { ... } }`
//! properties overlaid onto ONE canonical native default table.
//!
//! Every reachable visible hold, selected form, swing, thread, painting, flow op, scene flag, and
//! `book.look` key is validated against **strict closed-world allowlists** derived directly from
//! what `loader.rs` actually decodes so `native_gaps() == []` guarantees faithful native GPU
//! rendering.

use std::collections::BTreeSet;

use serde::Serialize;
use serde_json::{Map, Value};

use super::bones::decode_swing;
use super::fields::{
    is_js_only_procedural_shape, is_native_procedural_shape, native_shape_param_keys, FlowOp,
    ThreadSpec,
};
use super::loader::{
    decode_hold_effects, decode_hold_turn, parse_hex_color, uncovered_image_backplates,
};
use super::path::FlowPath;
use super::stream::Streams;
use super::{
    default_depth_params, default_paint_style_params, DEFAULT_GLOW, MAX_HOLD_EFFECTS,
    MAX_THREAD_FOLLOWS,
};

/// Canonical native `Book { style { ... } }` surface property allowlist.
pub const NATIVE_BOOK_STYLE_KEYS: &[&str] = &[
    "ground",
    "bg",
    "relief",
    "grain",
    "bristle",
    "bristles",
    "paper",
    "matte",
    "glow",
    "vivid",
    "saturation",
    "contrast",
    "lightX",
    "lightY",
    "lightHeight",
    "darker",
    "smaller",
    "darkFrom",
    "darkOver",
    "wideBy",
    "strength",
    "vary",
];

/// JS-only Studio surface dials paired with their exact neutral default from JS `PLAIN`
/// (`libs/particle-shapes/src/styles.js`). They remain editable in `.pc` `Book { style { ... } }`
/// while Studio still uses the JS preview, but ALWAYS emit `UnsupportedLookFeature` in
/// `native_gaps()` whenever they differ from their neutral default.
pub const JS_ONLY_BOOK_STYLE_DIALS: &[(&str, f64)] = &[
    ("fat", 1.0),
    ("dry", 0.5),
    ("dab", 0.0),
    ("big", 1.0),
    ("longest", 0.0),
    ("bend", 0.0),
    ("brushScale", 1.0),
    ("glowWide", 5.0),
    ("tone", 0.0),
    ("rainbow", 0.0),
    ("twinkle", 0.0),
    ("snap", 0.0),
    ("outlines", 0.0),
    ("trail", 0.0),
    ("painterly", 0.0),
    ("accumulate", 0.0),
    ("framed", 0.0),
    ("pigmentMix", 0.0),
    ("depthBrush", 0.0),
    ("flowOrient", 0.0),
];

fn js_only_dial_neutral(key: &str) -> Option<f64> {
    JS_ONLY_BOOK_STYLE_DIALS
        .iter()
        .find_map(|&(k, neutral)| (k == key).then_some(neutral))
}

/// Returns `true` when `key` is a valid concrete native Brushwork surface style key.
pub fn is_native_book_style_key(key: &str) -> bool {
    NATIVE_BOOK_STYLE_KEYS.contains(&key)
}

/// Validates that `(key, val)` is an allowed `Book { style { ... } }` edit (either a native
/// surface key or a known Studio JS surface dial, never a legacy `preset`/`style` or typo key,
/// and never a boolean where a finite number is required). `null` removes the declaration.
pub fn validate_native_book_style_entry(key: &str, val: &Value) -> Result<(), String> {
    if val.is_null() {
        if is_native_book_style_key(key)
            || js_only_dial_neutral(key).is_some()
            || matches!(key, "mark" | "blend")
        {
            return Ok(());
        }
        return Err(format!(
            "unsupported Brushwork book style key \"{key}\" (legacy presets and unknown keys are not allowed)"
        ));
    }
    match key {
        "ground" | "bg" => {
            if parse_color_value(val).is_none() {
                return Err(format!(
                    "book style \"{key}\" must be a hex color string or [r, g, b] array"
                ));
            }
            Ok(())
        }
        "mark" => {
            let ok = val.as_str().is_some_and(|s| {
                matches!(
                    s,
                    "brush" | "stroke" | "grain" | "soft" | "chalk" | "star" | "ring" | "tile"
                )
            });
            if !ok {
                return Err("book style \"mark\" must be a valid mark kind".to_string());
            }
            Ok(())
        }
        "blend" => {
            let ok = val
                .as_str()
                .is_some_and(|s| matches!(s, "paint" | "light" | "ink"));
            if !ok {
                return Err("book style \"blend\" must be \"paint\", \"light\", or \"ink\"".to_string());
            }
            Ok(())
        }
        "trail" => {
            let ok = val
                .as_f64()
                .is_some_and(|v| v.is_finite() && (0.0..1.0).contains(&v));
            if !ok {
                return Err("book style \"trail\" must be a finite number in [0, 1)".to_string());
            }
            Ok(())
        }
        k if is_native_book_style_key(k) || js_only_dial_neutral(k).is_some() => {
            if !val.as_f64().is_some_and(|n| n.is_finite() && (n as f32).is_finite()) {
                return Err(format!("book style \"{key}\" must be a finite f32 number"));
            }
            Ok(())
        }
        _ => Err(format!(
            "unsupported Brushwork book style key \"{key}\" (legacy presets and unknown keys are not allowed)"
        )),
    }
}

/// One structured capability gap between a `BookDocument` and the pure-Rust native GPU renderer.
///
/// Every variant represents a genuine native capability gap (no `Approximate` loophole): when
/// [`native_gaps`] returns empty, the native GPU engine renders every reachable visible hold
/// faithfully; when non-empty, export must either refuse (invalid shape) or declare `brushwork-js`.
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
    UnsupportedFormFeature {
        entity: String,
        form: String,
        feature: String,
    },
    UnsupportedSceneFeature {
        scene: String,
        feature: String,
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

/// Immutable baseline look snapshot captured at load time so `apply_preview_patch` can overlay
/// live dial edits and `clear_preview_patch` restores exact authored `.pc` state atomically.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct BaseBookLook {
    pub(super) ground_rgb: [f32; 3],
    pub(super) paint_style_params: [f32; 16],
    pub(super) depth_params: [f32; 4],
    pub(super) glow: f32,
    pub(super) wide_by: f32,
    pub(super) strength: f32,
    pub(super) vary: f32,
}

/// Applies concrete native surface style fields from `obj` onto mutable look parameters.
/// Shared by both initial load (`resolve_book_look`) and transactional live preview
/// (`apply_preview_patch`) so initial render and live dial scrub use identical clamping/precedence.
#[allow(clippy::too_many_arguments)]
pub(super) fn apply_native_look_fields(
    obj: &Map<String, Value>,
    style16: &mut [f32; 16],
    depth_params: &mut [f32; 4],
    glow: &mut f32,
    ground_rgb: &mut Option<[f32; 3]>,
    wide_by: &mut f32,
    strength: &mut f32,
    vary: &mut f32,
) {
    if let Some(bg) = obj.get("ground").or_else(|| obj.get("bg")) {
        if let Some(rgb) = parse_color_value(bg) {
            *ground_rgb = Some(rgb);
        }
    }
    if let Some(v) = num_from(obj, "relief") {
        style16[0] = v.clamp(0.0, 2.0);
    }
    if let Some(g) = num_from(obj, "grain") {
        if let Some(bristles) = num_from(obj, "bristles") {
            style16[1] = ((bristles.clamp(0.0, 24.0) / 12.0).clamp(0.0, 1.5) * g.clamp(0.0, 1.5))
                .clamp(0.0, 1.5);
        } else {
            style16[1] = g.clamp(0.0, 1.5);
        }
    } else if let Some(v) = num_from(obj, "bristle") {
        style16[1] = v.clamp(0.0, 1.5);
    } else if let Some(bristles) = num_from(obj, "bristles") {
        style16[1] = (bristles.clamp(0.0, 24.0) / 12.0).clamp(0.0, 1.5);
    }
    if let Some(v) = num_from(obj, "paper") {
        style16[2] = v.clamp(0.0, 2.0);
    }
    if let Some(v) = num_from(obj, "matte") {
        style16[3] = v.clamp(0.0, 1.0);
    }
    if let Some(v) = num_from(obj, "vivid").or_else(|| num_from(obj, "saturation")) {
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
        *glow = v.clamp(0.0, 1.5);
    }
    if let Some(v) = num_from(obj, "wideBy") {
        *wide_by = v.clamp(0.1, 8.0);
    }
    if let Some(v) = num_from(obj, "strength") {
        *strength = v.clamp(0.0, 2.0);
    }
    if let Some(v) = num_from(obj, "vary") {
        *vary = v.clamp(0.0, 2.0);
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
}

/// Validates and merges a transactional preview `look` map onto the raw authored `.pc` look map,
/// then runs the exact same [`resolve_book_look`] pipeline so live preview is bit-identical to commit
/// (including coupled knobs like `bristles` over authored `grain`).
pub(super) fn resolve_preview_look_overlay(
    authored_raw: &Map<String, Value>,
    authored_base: BaseBookLook,
    transparent: bool,
    obj: &Map<String, Value>,
) -> Result<BaseBookLook, String> {
    for (k, v) in obj {
        if v.is_null() {
            continue;
        }
        if !is_native_book_style_key(k) {
            // Allow known JS-only dials to be ignored cleanly during live Studio scrub, while
            // rejecting unknown/typo keys or malformed types fail-closed.
            if js_only_dial_neutral(k).is_some() || matches!(k.as_str(), "mark" | "blend") {
                validate_native_book_style_entry(k, v)?;
                continue;
            }
            return Err(format!("unknown preview look key \"{k}\""));
        }
        validate_native_book_style_entry(k, v)?;
    }
    let mut merged = authored_raw.clone();
    for (k, v) in obj {
        if v.is_null() {
            merged.remove(k);
        } else if is_native_book_style_key(k) {
            merged.insert(k.clone(), v.clone());
        }
    }
    let resolved = resolve_book_look(Some(&Value::Object(merged)), transparent);
    let mut style16 = resolved.paint_style_params;
    for v in &mut style16 {
        if !v.is_finite() {
            *v = 0.0;
        }
    }
    Ok(BaseBookLook {
        ground_rgb: resolved.ground_rgb.unwrap_or(authored_base.ground_rgb),
        paint_style_params: style16,
        depth_params: resolved.depth_params,
        glow: resolved.glow.clamp(0.0, 3.0),
        wide_by: resolved.wide_by,
        strength: resolved.strength,
        vary: resolved.vary,
    })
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
        if (clean.len() == 3 || clean.len() == 6) && clean.chars().all(|c| c.is_ascii_hexdigit()) {
            return Some(parse_hex_color(hex));
        }
        return None;
    }
    if let Some(arr) = val.as_array() {
        if arr.len() >= 3 {
            let r = arr[0].as_f64()?;
            let g = arr[1].as_f64()?;
            let b = arr[2].as_f64()?;
            if r.is_finite() && g.is_finite() && b.is_finite() {
                return Some([
                    (r / 255.0).clamp(0.0, 1.0) as f32,
                    (g / 255.0).clamp(0.0, 1.0) as f32,
                    (b / 255.0).clamp(0.0, 1.0) as f32,
                ]);
            }
        }
    }
    None
}

fn num_from(obj: &Map<String, Value>, key: &str) -> Option<f32> {
    obj.get(key)?
        .as_f64()
        .filter(|v| v.is_finite())
        .map(|v| v as f32)
}

/// Resolves `book.look` / `book.style` strictly onto ONE native `PaintStyle` defaults table.
///
/// Closed-world validation: every key in `book.look` must be a supported native surface knob with
/// a strict finite numeric or color value (no booleans for numbers; unknown keys are ALWAYS gaps,
/// even if `0`/`false`).
pub(super) fn resolve_book_look(book_look: Option<&Value>, transparent: bool) -> ResolvedBookLook {
    let mut style16 = default_paint_style_params(transparent);
    let mut depth_params = default_depth_params();
    let mut glow = DEFAULT_GLOW;
    let mut ground_rgb: Option<[f32; 3]> = None;
    let mut wide_by = 1.0_f32;
    let mut strength = 1.0_f32;
    let mut vary = 0.0_f32;
    let mut gaps = Vec::new();

    let Some(look_val) = book_look else {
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

    if look_val.is_null() {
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
    }

    if let Some(raw) = look_val.as_str() {
        let trimmed = raw.trim();
        if !trimmed.is_empty()
            && !matches!(trimmed.to_ascii_lowercase().as_str(), "painted" | "brushed")
        {
            gaps.push(NativeGap::UnsupportedLookPreset {
                preset: trimmed.to_string(),
            });
        }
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
    }

    let Some(obj) = look_val.as_object() else {
        gaps.push(NativeGap::UnsupportedLookFeature {
            feature: "look".to_string(),
            detail: "expected object or string".to_string(),
        });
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

    // Strict closed-world key & type validation for every field in `book.look`.
    for (key, val) in obj {
        if val.is_null() {
            continue;
        }
        match key.as_str() {
            "preset" | "style" => {
                if let Some(raw) = val.as_str().map(str::trim).filter(|s| !s.is_empty()) {
                    if !matches!(raw.to_ascii_lowercase().as_str(), "painted" | "brushed") {
                        gaps.push(NativeGap::UnsupportedLookPreset {
                            preset: raw.to_string(),
                        });
                    }
                } else {
                    gaps.push(NativeGap::UnsupportedLookFeature {
                        feature: key.clone(),
                        detail: "expected string preset".to_string(),
                    });
                }
            }
            "mark" => match val.as_str() {
                Some("brush") => {}
                Some(other) => gaps.push(NativeGap::UnsupportedLookFeature {
                    feature: "mark".to_string(),
                    detail: other.to_string(),
                }),
                None => gaps.push(NativeGap::UnsupportedLookFeature {
                    feature: "mark".to_string(),
                    detail: "expected string".to_string(),
                }),
            },
            "blend" => match val.as_str() {
                Some("paint") => {}
                Some(other) => gaps.push(NativeGap::UnsupportedLookFeature {
                    feature: "blend".to_string(),
                    detail: other.to_string(),
                }),
                None => gaps.push(NativeGap::UnsupportedLookFeature {
                    feature: "blend".to_string(),
                    detail: "expected string".to_string(),
                }),
            },
            "ground" | "bg" => {
                if parse_color_value(val).is_none() {
                    gaps.push(NativeGap::UnsupportedLookFeature {
                        feature: key.clone(),
                        detail: "invalid color value".to_string(),
                    });
                }
            }
            other if is_native_book_style_key(other) => {
                if !val
                    .as_f64()
                    .is_some_and(|n| n.is_finite() && (n as f32).is_finite())
                {
                    gaps.push(NativeGap::UnsupportedLookFeature {
                        feature: key.clone(),
                        detail: "expected finite f32 number".to_string(),
                    });
                }
            }
            other if js_only_dial_neutral(other).is_some() => {
                // Known JS-only dial: neutral value matching JS `PLAIN` is a no-op; any other
                // numeric value (e.g. `fat: 0` when neutral is `1`) or non-numeric value is a gap.
                let neutral = js_only_dial_neutral(other).unwrap_or(0.0);
                let is_neutral = val
                    .as_f64()
                    .is_some_and(|n| n.is_finite() && (n - neutral).abs() <= 1e-6);
                if !is_neutral {
                    gaps.push(NativeGap::UnsupportedLookFeature {
                        feature: key.clone(),
                        detail: match val {
                            Value::Number(n) => n.to_string(),
                            Value::String(s) => s.clone(),
                            Value::Bool(b) => b.to_string(),
                            _ => "unsupported value".to_string(),
                        },
                    });
                }
            }
            _ => {
                // Unknown/typo key: ALWAYS a gap (even when `0` or `false`).
                gaps.push(NativeGap::UnsupportedLookFeature {
                    feature: key.clone(),
                    detail: "unknown look key".to_string(),
                });
            }
        }
    }

    apply_native_look_fields(
        obj,
        &mut style16,
        &mut depth_params,
        &mut glow,
        &mut ground_rgb,
        &mut wide_by,
        &mut strength,
        &mut vary,
    );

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

/// Resolves the default form name for an entity object (`main` if present, otherwise first key).
fn default_form_name(forms: &Map<String, Value>) -> Option<&str> {
    if forms.contains_key("main") {
        Some("main")
    } else {
        forms.keys().next().map(String::as_str)
    }
}

/// Reachability scope for entity forms in a `BookDocument`:
/// - `All` ONLY when `book.scenes` is absent (standalone entity-only book).
/// - `Scoped(set)` whenever `book.scenes` is present (including empty `[]` -> empty `set`),
///   so unused/hidden entity forms are skipped identically in both `loader.rs` and `native_gaps()`.
pub(super) enum ReachableForms {
    All,
    Scoped(BTreeSet<(String, String)>),
}

impl ReachableForms {
    pub(super) fn contains(&self, eid: &str, fid: &str) -> bool {
        match self {
            Self::All => true,
            Self::Scoped(set) => set.contains(&(eid.to_string(), fid.to_string())),
        }
    }
}

/// Computes the exact set of `(entity_id, form_id)` pairs reachable from visible scene holds.
///
/// Shared by both [`native_gaps`] and [`super::loader`] so unreachable/hidden entities never cause
/// false-positive capability downgrades or unnecessary procedural cloud synthesis failures.
pub(super) fn reachable_entity_forms(book: &Value) -> ReachableForms {
    let entities = book.get("entities").and_then(Value::as_object);
    let Some(scenes) = book.get("scenes").and_then(Value::as_array) else {
        return ReachableForms::All;
    };

    let mut out = BTreeSet::new();

    fn collect_holds(
        holds: &Map<String, Value>,
        entities: Option<&Map<String, Value>>,
        out: &mut BTreeSet<(String, String)>,
    ) {
        for (hid, hval) in holds {
            let Some(h_obj) = hval.as_object() else { continue };
            let is_hidden = h_obj.get("visible").and_then(Value::as_bool) == Some(false)
                || h_obj.get("alpha").and_then(Value::as_f64).is_some_and(|a| a <= 0.0);
            if is_hidden {
                continue;
            }
            if h_obj.get("is").map_or(true, Value::is_null) {
                let target_ent = h_obj.get("of").and_then(Value::as_str).unwrap_or(hid.as_str());
                let form_name = h_obj
                    .get("as")
                    .and_then(Value::as_str)
                    .map(str::to_string)
                    .or_else(|| {
                        entities
                            .and_then(|m| m.get(target_ent))
                            .and_then(Value::as_object)
                            .and_then(|e| e.get("forms"))
                            .and_then(Value::as_object)
                            .and_then(default_form_name)
                            .map(str::to_string)
                    })
                    .unwrap_or_else(|| "main".to_string());
                out.insert((target_ent.to_string(), form_name));
            }
            if let Some(children) = h_obj.get("children").and_then(Value::as_object) {
                collect_holds(children, entities, out);
            }
        }
    }

    for sc in scenes {
        if let Some(holds) = sc.get("holds").and_then(Value::as_object) {
            collect_holds(holds, entities, &mut out);
        }
    }
    ReachableForms::Scoped(out)
}

fn is_valid_hex_str(s: &str) -> bool {
    let clean = s.trim();
    if let Some(hex) = clean.strip_prefix('#') {
        (hex.len() == 3 || hex.len() == 6) && hex.bytes().all(|b| b.is_ascii_hexdigit())
    } else {
        false
    }
}

/// Validates that a named painting entry in `book.paintings` will actually decode >= 1 dot in `loader.rs`.
fn painting_entry_is_natively_decodable<'a>(
    p_val: &Value,
    resolve_asset: &impl Fn(&str) -> Option<&'a [u8]>,
) -> Result<(), &'static str> {
    if let Some(asset_key) = crate::dwpt::dwpt_ref_asset(p_val) {
        let Some(bytes) = resolve_asset(asset_key) else {
            return Err("missing dwpt asset");
        };
        let decoded = crate::dwpt::decode_dwpt(bytes).map_err(|_| "corrupt dwpt asset")?;
        if decoded.x.is_empty() || decoded.x.len() != decoded.y.len() {
            return Err("empty or mismatched dwpt asset");
        }
        return Ok(());
    }
    let Some(p_obj) = p_val.as_object() else {
        return Err("non-object painting");
    };
    let Some(xs) = p_obj.get("x").and_then(Value::as_array) else {
        return Err("missing x/y arrays");
    };
    let Some(ys) = p_obj.get("y").and_then(Value::as_array) else {
        return Err("missing x/y arrays");
    };
    if xs.is_empty() || xs.len() != ys.len() {
        return Err("empty or mismatched x/y arrays");
    }
    Ok(())
}

/// Strict allowlist of book root keys decoded by `loader.rs` or canonical document metadata.
const NATIVE_BOOK_ROOT_KEYS: &[&str] = &[
    "name",
    "title",
    "id",
    "version",
    "format",
    "description",
    "author",
    "palette",
    "ground",
    "bg",
    "transparent",
    "look",
    "style",
    "interface",
    "roleDefaults",
    "tokenBindings",
    "paintings",
    "entities",
    "scenes",
    "backplates",
    "changes",
    "change",
    "layeredManifest",
    "cast",
];

/// Strict allowlist of scene keys decoded by `loader.rs` (`536..546`, `772`).
const NATIVE_SCENE_KEYS: &[&str] = &["name", "id", "label", "ground", "bg", "holds", "change"];

/// Strict allowlist of hold keys decoded by `loader.rs` (`574..690`, `737..757`).
const NATIVE_HOLD_KEYS: &[&str] = &[
    "of",
    "as",
    "at",
    "size",
    "depth",
    "order",
    "alpha",
    "visible",
    "dots",
    "brush",
    "palette",
    "turn",
    "effects",
    "follows",
    "children",
    "transition",
    "id",
    "name",
    "label",
];

/// Strict allowlist of entity keys decoded by `loader.rs` (`386..516`) + `fields.rs` (`346..428`).
const NATIVE_ENTITY_KEYS: &[&str] = &[
    "forms",
    "brush",
    "dots",
    "palette",
    "flows",
    "material",
    "solid",
    "pinBottom",
    "transition",
    "id",
    "name",
    "label",
    "kind",
    "say",
    "role",
];

/// Strict allowlist of form keys decoded by `loader.rs` (`407..505`) + `fields.rs` (`346..385`).
const NATIVE_FORM_KEYS: &[&str] = &[
    "painting",
    "thread",
    "swing",
    "runs",
    "arrows",
    "flows",
    "palette",
    "material",
    "solid",
    "pinBottom",
    "name",
    "label",
];

/// Strict allowlist of `runs` keys decoded by `loader.rs` (`457..465`).
const NATIVE_RUNS_KEYS: &[&str] = &["by", "speed", "round"];

/// Strict allowlist of swing keys decoded by `decode_swing` in `bones.rs`.
const NATIVE_SWING_KEYS: &[&str] = &[
    "part",
    "about",
    "angle",
    "duration",
    "phase",
    "lag",
    "hinge",
    "set",
    "power",
    "joints",
];

/// Strict allowlist of thread keys decoded by `ThreadSpec::decode` in `fields.rs` (`419..466`).
const NATIVE_THREAD_KEYS: &[&str] = &["speed", "shimmer", "width", "sparks", "color", "colour"];

/// Validates that `turn` decodes cleanly via `decode_hold_turn` for every entry (no bad axis/angle).
fn validate_hold_turn_value(val: &Value) -> bool {
    match val {
        Value::Object(_) => decode_hold_turn(Some(val)).is_some(),
        Value::Array(list) => list.iter().all(|one| decode_hold_turn(Some(one)).is_some()),
        _ => false,
    }
}

/// Validates that `effects` is an array within `MAX_HOLD_EFFECTS` and every entry decodes cleanly
/// via `decode_hold_effects` (requires `returns: true`, finite `move`, `duration > 0`).
/// Object-typed `effects` is rejected to match JS `said.js:863`.
fn validate_hold_effects_value(val: &Value) -> bool {
    let Some(list) = val.as_array() else {
        return false;
    };
    if list.len() > MAX_HOLD_EFFECTS {
        return false;
    }
    list.iter()
        .all(|one| decode_hold_effects(Some(one)).1 == 1)
}

/// Resolves the `parts` table for a named painting (inline JSON or `.dwpt` binary) so `decode_swing`
/// validates `swing.part` against the real painting parts.
fn painting_parts_for<'a>(
    p_val: Option<&Value>,
    resolve_asset: &impl Fn(&str) -> Option<&'a [u8]>,
) -> Option<Vec<String>> {
    let val = p_val?;
    if let Some(asset_key) = crate::dwpt::dwpt_ref_asset(val) {
        let bytes = resolve_asset(asset_key)?;
        let decoded = crate::dwpt::decode_dwpt(bytes).ok()?;
        return Some(decoded.parts);
    }
    let arr = val.as_object()?.get("parts")?.as_array()?;
    Some(
        arr.iter()
            .filter_map(|v| v.as_str().map(str::to_string))
            .collect(),
    )
}

/// Inspects a Brushwork `BookDocument` JSON value across its reachable visible graph using strict
/// closed-world allowlists and actual decoders from `loader.rs` / `fields.rs` / `bones.rs`.
pub fn native_gaps<'a>(
    book: &Value,
    resolve_asset: impl Fn(&str) -> Option<&'a [u8]>,
) -> Vec<NativeGap> {
    let mut gaps = Vec::new();

    if let Some(book_obj) = book.as_object() {
        for (k, v) in book_obj {
            if v.is_null() || NATIVE_BOOK_ROOT_KEYS.contains(&k.as_str()) {
                continue;
            }
            gaps.push(NativeGap::UnsupportedLookFeature {
                feature: format!("book.{k}"),
                detail: "unknown book root key".to_string(),
            });
        }
    }

    for id in uncovered_image_backplates(book, &resolve_asset) {
        gaps.push(NativeGap::UncoveredBackplate { id });
    }

    let paintings = book.get("paintings").and_then(Value::as_object);
    let entities = book.get("entities").and_then(Value::as_object);
    let mut validated_forms: BTreeSet<(String, String)> = BTreeSet::new();
    let mut validated_entities: BTreeSet<String> = BTreeSet::new();

    fn collect_scene_hold_ids(holds: &Map<String, Value>, out: &mut BTreeSet<String>) {
        for (hid, hval) in holds {
            let Some(h_obj) = hval.as_object() else { continue };
            let is_hidden = h_obj.get("visible").and_then(Value::as_bool) == Some(false)
                || h_obj.get("alpha").and_then(Value::as_f64).is_some_and(|a| a <= 0.0);
            if is_hidden {
                continue;
            }
            out.insert(hid.clone());
            if let Some(children) = h_obj.get("children").and_then(Value::as_object) {
                collect_scene_hold_ids(children, out);
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn scan_holds<'a>(
        scene_name: &str,
        holds: &Map<String, Value>,
        scene_hold_ids: &BTreeSet<String>,
        entities: Option<&Map<String, Value>>,
        paintings: Option<&Map<String, Value>>,
        resolve_asset: &impl Fn(&str) -> Option<&'a [u8]>,
        validated_entities: &mut BTreeSet<String>,
        validated_forms: &mut BTreeSet<(String, String)>,
        gaps: &mut Vec<NativeGap>,
    ) {
        for (hid, hval) in holds {
            let Some(h_obj) = hval.as_object() else { continue };
            let is_hidden = h_obj.get("visible").and_then(Value::as_bool) == Some(false)
                || h_obj.get("alpha").and_then(Value::as_f64).is_some_and(|a| a <= 0.0);
            if is_hidden {
                continue;
            }
            for (k, v) in h_obj {
                if !v.is_null() && !NATIVE_HOLD_KEYS.contains(&k.as_str()) {
                    gaps.push(NativeGap::UnsupportedHoldFeature {
                        scene: scene_name.to_string(),
                        hold: hid.clone(),
                        feature: k.clone(),
                    });
                }
            }
            if let Some(turn) = h_obj.get("turn").filter(|v| !v.is_null()) {
                if !validate_hold_turn_value(turn) {
                    gaps.push(NativeGap::UnsupportedHoldFeature {
                        scene: scene_name.to_string(),
                        hold: hid.clone(),
                        feature: "turn".to_string(),
                    });
                }
            }
            if let Some(effects) = h_obj.get("effects").filter(|v| !v.is_null()) {
                if !validate_hold_effects_value(effects) {
                    gaps.push(NativeGap::UnsupportedHoldFeature {
                        scene: scene_name.to_string(),
                        hold: hid.clone(),
                        feature: "effects".to_string(),
                    });
                }
            }
            let mut selected_form_is_thread = false;
            if h_obj.get("is").map_or(true, Value::is_null) {
                let target_ent = h_obj.get("of").and_then(Value::as_str).unwrap_or(hid.as_str());
                let Some(e_obj) = entities
                    .and_then(|m| m.get(target_ent))
                    .and_then(Value::as_object)
                else {
                    gaps.push(NativeGap::UnsupportedEntity {
                        entity: target_ent.to_string(),
                        reason: format!("hold `{hid}` in scene `{scene_name}` references missing entity"),
                    });
                    if let Some(children) = h_obj.get("children").and_then(Value::as_object) {
                        scan_holds(
                            scene_name,
                            children,
                            scene_hold_ids,
                            entities,
                            paintings,
                            resolve_asset,
                            validated_entities,
                            validated_forms,
                            gaps,
                        );
                    }
                    continue;
                };
                validate_entity_root(target_ent, e_obj, validated_entities, gaps);
                let forms = e_obj.get("forms").and_then(Value::as_object);
                if forms.map_or(true, |m| m.is_empty()) {
                    if validated_forms.insert((target_ent.to_string(), String::new())) {
                        if let Some(shape) = e_obj
                            .get("shape")
                            .and_then(Value::as_str)
                        {
                            if !is_native_procedural_shape(shape) {
                                gaps.push(NativeGap::UnsupportedShape {
                                    entity: target_ent.to_string(),
                                    form: "main".to_string(),
                                    shape: shape.to_string(),
                                    js_supported: is_js_only_procedural_shape(shape),
                                });
                            }
                        }
                        gaps.push(NativeGap::UnsupportedEntity {
                            entity: target_ent.to_string(),
                            reason: "entity has no lowered `forms` map".to_string(),
                        });
                    }
                } else {
                    let forms_map = forms.unwrap();
                    let form_name = h_obj
                        .get("as")
                        .and_then(Value::as_str)
                        .or_else(|| default_form_name(forms_map))
                        .unwrap_or("main");
                    selected_form_is_thread = forms_map
                        .get(form_name)
                        .and_then(Value::as_object)
                        .and_then(|f| f.get("thread"))
                        .is_some_and(|v| !v.is_null());
                    if validated_forms.insert((target_ent.to_string(), form_name.to_string())) {
                        validate_entity_form(
                            target_ent,
                            e_obj,
                            form_name,
                            forms_map.get(form_name),
                            paintings,
                            resolve_asset,
                            gaps,
                        );
                    }
                }
            }
            // Thread `follows` parity check (matches JS `said.js:794-836` + Rust `loader.rs:737-756`):
            // - A thread hold MUST declare >= 2 (and <= MAX_THREAD_FOLLOWS) string targets held in this scene, non-self.
            // - A non-thread hold MUST NOT declare `follows`.
            let follows_val = h_obj.get("follows").filter(|v| !v.is_null());
            if selected_form_is_thread {
                let valid = follows_val
                    .and_then(Value::as_array)
                    .is_some_and(|arr| {
                        arr.len() >= 2
                            && arr.len() <= MAX_THREAD_FOLLOWS
                            && arr.iter().all(|item| {
                                item.as_str().is_some_and(|t| {
                                    t != hid.as_str() && scene_hold_ids.contains(t)
                                })
                            })
                    });
                if !valid {
                    gaps.push(NativeGap::UnsupportedHoldFeature {
                        scene: scene_name.to_string(),
                        hold: hid.clone(),
                        feature: "follows".to_string(),
                    });
                }
            } else if follows_val.is_some() {
                gaps.push(NativeGap::UnsupportedHoldFeature {
                    scene: scene_name.to_string(),
                    hold: hid.clone(),
                    feature: "follows".to_string(),
                });
            }
            if let Some(children) = h_obj.get("children").and_then(Value::as_object) {
                scan_holds(
                    scene_name,
                    children,
                    scene_hold_ids,
                    entities,
                    paintings,
                    resolve_asset,
                    validated_entities,
                    validated_forms,
                    gaps,
                );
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
            for (k, v) in sc_obj {
                if !v.is_null() && !NATIVE_SCENE_KEYS.contains(&k.as_str()) {
                    gaps.push(NativeGap::UnsupportedSceneFeature {
                        scene: sc_name.clone(),
                        feature: k.clone(),
                    });
                }
            }
            if let Some(holds) = sc_obj.get("holds").and_then(Value::as_object) {
                let mut scene_hold_ids = BTreeSet::new();
                collect_scene_hold_ids(holds, &mut scene_hold_ids);
                scan_holds(
                    &sc_name,
                    holds,
                    &scene_hold_ids,
                    entities,
                    paintings,
                    &resolve_asset,
                    &mut validated_entities,
                    &mut validated_forms,
                    &mut gaps,
                );
            }
        }
    } else if let Some(ents) = entities {
        // Standalone scene-less book (`ReachableForms::All`): validate all entities & forms so
        // `native_gaps()` matches `loader.rs` reachability identically.
        for (eid, eval) in ents {
            let Some(e_obj) = eval.as_object() else { continue };
            validate_entity_root(eid, e_obj, &mut validated_entities, &mut gaps);
            if let Some(forms_map) = e_obj.get("forms").and_then(Value::as_object) {
                for (fid, fval) in forms_map {
                    if validated_forms.insert((eid.clone(), fid.clone())) {
                        validate_entity_form(
                            eid,
                            e_obj,
                            fid,
                            Some(fval),
                            paintings,
                            &resolve_asset,
                            &mut gaps,
                        );
                    }
                }
            }
        }
    }

    let transparent = book.get("transparent").and_then(Value::as_bool).unwrap_or(false);
    let resolved = resolve_book_look(book.get("look").or_else(|| book.get("style")), transparent);
    gaps.extend(resolved.gaps);
    gaps
}

fn validate_entity_root(
    eid: &str,
    e_obj: &Map<String, Value>,
    validated_entities: &mut BTreeSet<String>,
    gaps: &mut Vec<NativeGap>,
) {
    if !validated_entities.insert(eid.to_string()) {
        return;
    }
    for (k, v) in e_obj {
        if !v.is_null() && !NATIVE_ENTITY_KEYS.contains(&k.as_str()) {
            gaps.push(NativeGap::UnsupportedEntity {
                entity: eid.to_string(),
                reason: format!("unsupported entity key `{k}`"),
            });
        }
    }
}

fn validate_flows_value(
    eid: &str,
    fid: &str,
    flows_val: &Value,
    gaps: &mut Vec<NativeGap>,
) {
    let Some(flows) = flows_val.as_array() else {
        gaps.push(NativeGap::UnsupportedFormFeature {
            entity: eid.to_string(),
            form: fid.to_string(),
            feature: "flows".to_string(),
        });
        return;
    };
    for flow in flows {
        let Some(fmap) = flow.as_object() else {
            gaps.push(NativeGap::UnsupportedFlowOp {
                entity: eid.to_string(),
                form: fid.to_string(),
                op: "non-object".to_string(),
            });
            continue;
        };
        let Some(decoded) = FlowOp::decode(fmap) else {
            let op = fmap
                .get("kind")
                .or_else(|| fmap.get("op"))
                .and_then(Value::as_str)
                .unwrap_or("unknown")
                .to_string();
            gaps.push(NativeGap::UnsupportedFlowOp {
                entity: eid.to_string(),
                form: fid.to_string(),
                op,
            });
            continue;
        };
        let allowed = FlowOp::allowed_keys(decoded.kind);
        for (fk, fv) in fmap {
            if !fv.is_null() && !allowed.contains(&fk.as_str()) {
                gaps.push(NativeGap::UnsupportedFormFeature {
                    entity: eid.to_string(),
                    form: fid.to_string(),
                    feature: format!("flows.{fk}"),
                });
            }
        }
    }
}

fn validate_entity_form<'a>(
    eid: &str,
    e_obj: &Map<String, Value>,
    fid: &str,
    form_val: Option<&Value>,
    paintings: Option<&Map<String, Value>>,
    resolve_asset: &impl Fn(&str) -> Option<&'a [u8]>,
    gaps: &mut Vec<NativeGap>,
) {
    let Some(f_obj) = form_val.and_then(Value::as_object) else {
        gaps.push(NativeGap::UnsupportedEntity {
            entity: eid.to_string(),
            reason: format!("selected form `{fid}` is missing or not an object"),
        });
        return;
    };

    // Strict closed-world form key allowlist (`spin`, `only`, `body`, `still`, `brush`, `dots`, `density` caught).
    for (k, v) in f_obj {
        if !v.is_null() && !NATIVE_FORM_KEYS.contains(&k.as_str()) {
            gaps.push(NativeGap::UnsupportedFormFeature {
                entity: eid.to_string(),
                form: fid.to_string(),
                feature: k.clone(),
            });
        }
    }

    // Strict closed-world `runs` key allowlist (`runs.radial` etc. caught).
    if let Some(runs_val) = f_obj.get("runs").filter(|v| !v.is_null()) {
        if let Some(r_obj) = runs_val.as_object() {
            for (k, v) in r_obj {
                if !v.is_null() && !NATIVE_RUNS_KEYS.contains(&k.as_str()) {
                    gaps.push(NativeGap::UnsupportedFormFeature {
                        entity: eid.to_string(),
                        form: fid.to_string(),
                        feature: format!("runs.{k}"),
                    });
                }
            }
        } else {
            gaps.push(NativeGap::UnsupportedFormFeature {
                entity: eid.to_string(),
                form: fid.to_string(),
                feature: "runs".to_string(),
            });
        }
    }

    // Resolve painting parts if this form references a named painting (used by `decode_swing`).
    let p_parts = f_obj
        .get("painting")
        .and_then(Value::as_str)
        .and_then(|p_name| paintings.and_then(|m| m.get(p_name)))
        .and_then(|p_val| painting_parts_for(Some(p_val), resolve_asset));

    // Strict closed-world swing validation calling the ACTUAL `decode_swing` decoder!
    if let Some(swing_val) = f_obj.get("swing").filter(|v| !v.is_null()) {
        if let Some(swings) = swing_val.as_array() {
            for sw in swings {
                let Some(sw_obj) = sw.as_object() else {
                    gaps.push(NativeGap::UnsupportedFormFeature {
                        entity: eid.to_string(),
                        form: fid.to_string(),
                        feature: "swing".to_string(),
                    });
                    continue;
                };
                for (k, v) in sw_obj {
                    if !v.is_null() && !NATIVE_SWING_KEYS.contains(&k.as_str()) {
                        gaps.push(NativeGap::UnsupportedFormFeature {
                            entity: eid.to_string(),
                            form: fid.to_string(),
                            feature: format!("swing.{k}"),
                        });
                    }
                }
                if decode_swing(sw_obj, p_parts.as_deref()).is_none() {
                    gaps.push(NativeGap::UnsupportedFormFeature {
                        entity: eid.to_string(),
                        form: fid.to_string(),
                        feature: "swing".to_string(),
                    });
                }
            }
        } else {
            gaps.push(NativeGap::UnsupportedFormFeature {
                entity: eid.to_string(),
                form: fid.to_string(),
                feature: "swing".to_string(),
            });
        }
    }

    // Strict closed-world thread validation calling `ThreadSpec::decode` + value-type checks.
    let has_valid_thread = ThreadSpec::decode(e_obj, f_obj, parse_hex_color).is_some();
    if let Some(thread_val) = f_obj.get("thread").filter(|v| !v.is_null()) {
        if let Some(tobj) = thread_val.as_object() {
            for (k, v) in tobj {
                if v.is_null() {
                    continue;
                }
                if !NATIVE_THREAD_KEYS.contains(&k.as_str()) {
                    gaps.push(NativeGap::UnsupportedFormFeature {
                        entity: eid.to_string(),
                        form: fid.to_string(),
                        feature: format!("thread.{k}"),
                    });
                    continue;
                }
                let val_ok = match k.as_str() {
                    "speed" | "shimmer" | "width" => v.as_f64().is_some_and(f64::is_finite),
                    "sparks" => v.is_boolean(),
                    "color" | "colour" => v.as_str().is_some_and(is_valid_hex_str),
                    _ => true,
                };
                if !val_ok {
                    gaps.push(NativeGap::UnsupportedFormFeature {
                        entity: eid.to_string(),
                        form: fid.to_string(),
                        feature: format!("thread.{k}"),
                    });
                }
            }
            if !has_valid_thread {
                gaps.push(NativeGap::UnsupportedFormFeature {
                    entity: eid.to_string(),
                    form: fid.to_string(),
                    feature: "thread".to_string(),
                });
            }
        } else {
            gaps.push(NativeGap::UnsupportedFormFeature {
                entity: eid.to_string(),
                form: fid.to_string(),
                feature: "thread".to_string(),
            });
        }
    }

    // Strict `arrows` validation through the ACTUAL native decoders (`FlowPath::from_arrows` and
    // `Streams::from_arrows`) + closed-world arrow/swirl key checks so returning arrows, unknown
    // arrow keys, short paths without `reach`, and multiple full-width guides NEVER report zero gaps.
    if let Some(arrows_val) = f_obj.get("arrows").filter(|v| !v.is_null()) {
        let valid = arrows_val.as_array().is_some_and(|arr| {
            let mut full_width_count = 0usize;
            arr.iter().all(|ar| {
                let Some(ar_obj) = ar.as_object() else {
                    return false;
                };
                if ar_obj
                    .keys()
                    .any(|k| !matches!(k.as_str(), "path" | "speed" | "reach" | "returns" | "swirl" | "size"))
                {
                    return false;
                }
                if let Some(ret_v) = ar_obj.get("returns").filter(|v| !v.is_null()) {
                    if !ret_v.is_boolean() {
                        return false;
                    }
                }
                let has_swirl = match ar_obj.get("swirl").filter(|v| !v.is_null()) {
                    None => false,
                    Some(Value::Object(sw)) => {
                        if sw
                            .keys()
                            .any(|k| !matches!(k.as_str(), "at" | "size" | "turns" | "inward"))
                        {
                            return false;
                        }
                        if let Some(at_v) = sw.get("at").filter(|v| !v.is_null()) {
                            let valid_at = at_v.as_array().is_some_and(|a| {
                                a.len() == 2
                                    && a.iter()
                                        .all(|n| n.as_f64().is_some_and(|f| f.is_finite()))
                            });
                            if !valid_at {
                                return false;
                            }
                        }
                        true
                    }
                    Some(_) => return false,
                };
                if let Some(size_v) = ar_obj.get("size").filter(|v| !v.is_null()) {
                    if !has_swirl {
                        return false;
                    }
                    let valid_size = size_v
                        .as_f64()
                        .is_some_and(|f| f.is_finite() && f > 0.0 && f <= 1.0);
                    if !valid_size {
                        return false;
                    }
                }
                let slice = std::slice::from_ref(ar);
                if FlowPath::from_arrows(slice).is_some() {
                    full_width_count += 1;
                    full_width_count <= 1
                } else {
                    Streams::from_arrows(slice, &[], &[], true).is_some()
                }
            })
        });
        if !valid {
            gaps.push(NativeGap::UnsupportedFormFeature {
                entity: eid.to_string(),
                form: fid.to_string(),
                feature: "arrows".to_string(),
            });
        }
    }

    match f_obj.get("painting") {
        Some(Value::String(p_name)) => match paintings.and_then(|m| m.get(p_name)) {
            None => {
                gaps.push(NativeGap::MissingPainting {
                    entity: eid.to_string(),
                    form: fid.to_string(),
                    painting: p_name.to_string(),
                });
            }
            Some(p_val) => {
                if let Err(why) = painting_entry_is_natively_decodable(p_val, resolve_asset) {
                    gaps.push(NativeGap::MissingPainting {
                        entity: eid.to_string(),
                        form: fid.to_string(),
                        painting: format!("{p_name} ({why})"),
                    });
                }
            }
        },
        Some(Value::Object(proc_obj)) => {
            if let Some(shape) = proc_obj.get("shape").and_then(Value::as_str) {
                if !is_native_procedural_shape(shape) {
                    gaps.push(NativeGap::UnsupportedShape {
                        entity: eid.to_string(),
                        form: fid.to_string(),
                        shape: shape.to_string(),
                        js_supported: is_js_only_procedural_shape(shape),
                    });
                } else {
                    let allowed_params = native_shape_param_keys(shape);
                    for (pk, pv) in proc_obj {
                        if pv.is_null() {
                            continue;
                        }
                        match pk.as_str() {
                            "shape" => {}
                            "dots" => {
                                if !pv.as_f64().is_some_and(|n| n.is_finite() && n >= 1.0) {
                                    gaps.push(NativeGap::UnsupportedFormFeature {
                                        entity: eid.to_string(),
                                        form: fid.to_string(),
                                        feature: "painting.dots".to_string(),
                                    });
                                }
                            }
                            "colours" | "colors" | "palette" => {
                                let ok = pv.as_array().is_some_and(|arr| {
                                    !arr.is_empty()
                                        && arr
                                            .iter()
                                            .all(|c| c.as_str().is_some_and(is_valid_hex_str))
                                });
                                if !ok {
                                    gaps.push(NativeGap::UnsupportedFormFeature {
                                        entity: eid.to_string(),
                                        form: fid.to_string(),
                                        feature: format!("painting.{pk}"),
                                    });
                                }
                            }
                            other if allowed_params.contains(&other) => {
                                if !pv.as_f64().is_some_and(f64::is_finite) {
                                    gaps.push(NativeGap::UnsupportedFormFeature {
                                        entity: eid.to_string(),
                                        form: fid.to_string(),
                                        feature: format!("painting.{pk}"),
                                    });
                                }
                            }
                            _ => {
                                gaps.push(NativeGap::UnsupportedFormFeature {
                                    entity: eid.to_string(),
                                    form: fid.to_string(),
                                    feature: format!("painting.{pk}"),
                                });
                            }
                        }
                    }
                }
            } else {
                gaps.push(NativeGap::MissingPainting {
                    entity: eid.to_string(),
                    form: fid.to_string(),
                    painting: "inline painting object missing `shape`".to_string(),
                });
            }
        }
        Some(_) => {
            gaps.push(NativeGap::MissingPainting {
                entity: eid.to_string(),
                form: fid.to_string(),
                painting: "malformed painting value".to_string(),
            });
        }
        None => {
            if !has_valid_thread {
                gaps.push(NativeGap::MissingPainting {
                    entity: eid.to_string(),
                    form: fid.to_string(),
                    painting: "form has neither painting nor thread".to_string(),
                });
            }
        }
    }

    // Strict closed-world flow validation (array type, FlowOp::decode, and per-kind allowed keys).
    if let Some(flows_val) = f_obj
        .get("flows")
        .or_else(|| e_obj.get("flows"))
        .filter(|v| !v.is_null())
    {
        validate_flows_value(eid, fid, flows_val, gaps);
    }
}
