//! Living Brushwork actors for the multiplane builder.
//!
//! - Exact Hero-peel roles (`sky_base_0`, `clouds_1`, … `tree_6` / `trunk_N` / `canopy_N`,
//!   `character_7`, `bird_8`, `butterfly_9`, `foreground_10`) are matched **before** the fuzzy
//!   legacy names (`layer_07_foliage_oak_tree`, `layer_08_subject_traveler`, …).
//! - Actor roles route to `rig::rig_painting(kind, …)`; the returned swing array is normalized
//!   ONCE and then emitted verbatim into both the native `book.json` entity form (`forms.main.swing`)
//!   and the Paperclip `Bone(...) { Joint(...) }` source, so web, iOS and macOS play the same rig.

use serde_json::{json, Map, Value};

/// Exact Hero-peel roles, longest first so `sky_base_0` never reads as a shorter role.
const EXACT_PEEL_ROLES: &[&str] = &[
    "foreground",
    "character",
    "butterfly",
    "sky_base",
    "clouds",
    "canopy",
    "trunk",
    "light",
    "tree",
    "near",
    "bird",
    "far",
    "mid",
];

/// Roles rendered as rigged painted actors (never as a flat plane).
const ACTOR_ROLES: &[&str] = &["tree", "trunk", "canopy", "character", "bird", "butterfly"];

/// Paperclip `Joint` is a strict-args element: only these keys validate.
const JOINT_KEYS: &[&str] = &["about", "angle", "set", "late", "soft"];

/// Exact Hero-peel role from a layer id shaped `<role>_<n>` (or exactly `<role>`).
pub(super) fn exact_peel_role(layer_id: &str) -> Option<&'static str> {
    let id: String = layer_id
        .trim()
        .to_ascii_lowercase()
        .chars()
        .map(|c| if c == '-' || c == ' ' { '_' } else { c })
        .collect();
    EXACT_PEEL_ROLES.iter().copied().find(|role| {
        if id == *role {
            return true;
        }
        id.strip_prefix(role)
            .and_then(|rest| rest.strip_prefix('_'))
            .is_some_and(|rest| rest.chars().next().is_some_and(|c| c.is_ascii_digit()))
    })
}

/// Fuzzy actor role from legacy / blind-decomposition names (word tokens, never substrings,
/// so `street` is not a tree). Masses of distant trees stay scenery.
pub(super) fn fuzzy_actor_role(hay: &str) -> Option<&'static str> {
    let tokens: Vec<&str> = hay
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|t| !t.is_empty())
        .collect();
    let has = |words: &[&str]| tokens.iter().any(|t| words.contains(t));
    if has(&["far", "distant", "background", "forest", "trees", "treeline", "woods"]) {
        return None;
    }
    if tokens.iter().any(|t| t.starts_with("butterfl") || *t == "moth") {
        return Some("butterfly");
    }
    if has(&["bird", "birds", "gull", "seagull", "sparrow", "swallow", "crow", "heron", "robin"]) {
        return Some("bird");
    }
    if has(&["traveler", "traveller", "character", "person", "figure", "wanderer", "hiker"]) {
        return Some("character");
    }
    if has(&["trunk"]) {
        return Some("trunk");
    }
    if has(&["canopy"]) {
        return Some("canopy");
    }
    if has(&["tree", "oak", "willow", "maple", "birch", "pine"]) {
        return Some("tree");
    }
    None
}

/// `rig::rig_painting` kind for an actor role.
pub(super) fn actor_rig_kind(role: &str) -> Option<&'static str> {
    ACTOR_ROLES.iter().copied().find(|r| *r == role)
}

/// Scenery motion used when an actor layer cannot be rigged and must stay a plane.
pub(super) fn scenery_motion_role(role: &'static str) -> &'static str {
    match role {
        "tree" | "trunk" | "canopy" => "foliage",
        "character" | "bird" | "butterfly" => "subject",
        other => other,
    }
}

/// Multiplane depth for a rigged actor (matches the scenery depth ladder).
pub(super) fn actor_depth(role: &str) -> f32 {
    match role {
        "bird" => 0.40,
        "trunk" => 0.29,
        "tree" => 0.28,
        "canopy" => 0.27,
        "character" => 0.14,
        "butterfly" => 0.06,
        _ => 0.20,
    }
}

/// Gentle returning flight path for airborne actors (`move`, `duration`); grounded actors stay planted.
pub(super) fn actor_travel(role: &str, wind_scale: f32) -> Option<([f32; 2], f32)> {
    let pace = wind_scale.clamp(0.5, 2.0);
    match role {
        "bird" => Some(([0.22, -0.05], (16.0 / pace).clamp(8.0, 28.0))),
        "butterfly" => Some(([0.18, -0.08], (12.0 / pace).clamp(6.0, 22.0))),
        _ => None,
    }
}

/// Decorative meadow butterflies are only for legacy (unplanned) meadow / flower scenes.
pub(super) fn wants_meadow_butterflies<'a>(names: impl IntoIterator<Item = (&'a str, &'a str)>) -> bool {
    names.into_iter().any(|(id, label)| {
        let hay = format!("{id} {label}").to_ascii_lowercase();
        ["wildflower", "flower", "meadow", "garden", "blossom"]
            .iter()
            .any(|w| hay.contains(w))
    })
}

fn is_pc_ident(key: &str) -> bool {
    let mut chars = key.chars();
    chars
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

fn is_pc_representable(v: &Value) -> bool {
    match v {
        Value::Number(n) => n.as_f64().is_some_and(f64::is_finite),
        Value::String(_) | Value::Bool(_) => true,
        Value::Array(items) => items.iter().all(is_pc_representable),
        Value::Null | Value::Object(_) => false,
    }
}

/// Normalize a raw rig swing array so the native book and the `.pc` source carry identical data:
/// keeps identifier keys with literal values on each bone, and only strict `Joint` keys on joints.
pub(super) fn normalize_swing(raw: Vec<Value>) -> Vec<Value> {
    let mut out = Vec::with_capacity(raw.len());
    for bone in raw {
        let Value::Object(obj) = bone else { continue };
        let mut clean = Map::new();
        for (k, v) in obj {
            if k == "joints" {
                let joints: Vec<Value> = v
                    .as_array()
                    .map(|arr| {
                        arr.iter()
                            .filter_map(Value::as_object)
                            .map(|j| {
                                j.iter()
                                    .filter(|(jk, jv)| {
                                        JOINT_KEYS.contains(&jk.as_str()) && is_pc_representable(jv)
                                    })
                                    .map(|(jk, jv)| (jk.clone(), jv.clone()))
                                    .collect::<Map<String, Value>>()
                            })
                            .filter(|j| !j.is_empty())
                            .map(Value::Object)
                            .collect()
                    })
                    .unwrap_or_default();
                if !joints.is_empty() {
                    clean.insert(k, Value::Array(joints));
                }
            } else if is_pc_ident(&k) && is_pc_representable(&v) {
                clean.insert(k, v);
            }
        }
        if clean.keys().any(|k| k != "part") {
            out.push(Value::Object(clean));
        }
    }
    out
}

/// Offset every bone phase so sibling actors sharing one rig never flap in lockstep.
pub(super) fn offset_swing_phase(swing: &mut [Value], offset: f64) {
    for bone in swing.iter_mut() {
        if let Some(obj) = bone.as_object_mut() {
            let phase = obj.get("phase").and_then(Value::as_f64).unwrap_or(0.0);
            obj.insert("phase".to_string(), json!(phase + offset));
        }
    }
}

/// Legacy bilateral wingbeat used only if the shared rig declines a painted butterfly. Takes the
/// legacy table's degrees and emits radians (`swing.angle` is radians everywhere, like the rig).
pub(super) fn legacy_wing_swing(angle_deg: f64, duration: f64) -> Vec<Value> {
    let angle = angle_deg.to_radians();
    vec![
        json!({ "part": "leftWing", "about": [0, 0], "hinge": [0, 1], "angle": angle, "duration": duration }),
        json!({ "part": "rightWing", "about": [0, 0], "hinge": [0, 1], "angle": -angle, "duration": duration }),
    ]
}

/// Total dots across every multiplane layer painting at the demo density (1.4).
const LAYER_DOTS_CAP: f32 = 59_000.0;
/// Density the per-role dot targets below are tuned for.
const LAYER_DOTS_REF_DENSITY: f32 = 1.4;

/// Per-role dot target at the reference density: broad planes get dense, stratified coverage so
/// Metal shows no holes; attached lights stay tiny; characters stay crisp but light.
fn layer_dot_target(role: &str) -> f32 {
    match role {
        "sky_base" => 14_500.0,
        "sky" => 11_000.0,
        "clouds" => 4_500.0,
        "far" => 5_500.0,
        "mid" => 3_500.0,
        "light" => 450.0,
        "near" => 9_000.0,
        "tree" | "foliage" => 8_500.0,
        "trunk" | "canopy" => 6_000.0,
        "character" | "subject" => 3_500.0,
        "bird" | "butterfly" => 1_800.0,
        "foreground" => 6_500.0,
        _ => 4_000.0,
    }
}

/// Weighted per-layer dot budgets (indexed like `roles`), scaled by `density` and kept under the
/// total cap so a typical 9-layer scene lands near 56k dots at density 1.4.
pub(super) fn layer_dot_budgets(roles: &[&str], density: f32) -> Vec<usize> {
    let scale = density.clamp(0.3, 1.8) / LAYER_DOTS_REF_DENSITY;
    let raw: Vec<f32> = roles.iter().map(|r| layer_dot_target(r) * scale).collect();
    let total: f32 = raw.iter().sum();
    let fit = if total > LAYER_DOTS_CAP { LAYER_DOTS_CAP / total } else { 1.0 };
    roles
        .iter()
        .zip(raw)
        .map(|(role, dots)| {
            let floor = if *role == "light" { 150.0 } else { 600.0 };
            (dots * fit).round().max(floor) as usize
        })
        .collect()
}

/// Brush factor per role: broad sky/scenery strokes are larger (fewer dots still cover), actors and
/// attached lights smaller so silhouettes and small glows stay crisp.
pub(super) fn layer_brush_factor(role: &str) -> f32 {
    match role {
        "sky_base" => 0.96,
        "sky" => 0.92,
        "clouds" => 0.86,
        "far" => 0.80,
        "near" => 0.74,
        "mid" | "foliage" | "foreground" | "tree" | "canopy" => 0.70,
        "trunk" => 0.64,
        "subject" | "character" => 0.52,
        "bird" | "butterfly" => 0.48,
        "light" => 0.42,
        _ => 0.62,
    }
}

/// Layer image aspect (height / width) read from its header; `0.75` (the 4:3 page) if unreadable.
pub(super) fn layer_aspect(layer_bytes: &[u8]) -> f32 {
    image::ImageReader::new(std::io::Cursor::new(layer_bytes))
        .with_guessed_format()
        .ok()
        .and_then(|r| r.into_dimensions().ok())
        .filter(|(w, h)| *w > 0 && *h > 0)
        .map_or(0.75, |(w, h)| h as f32 / w as f32)
}

/// Web page measure (`particle-shapes/src/page.js`: `PAGE.wide`, `EYE`).
const PAGE_WIDE: f32 = 2.4;
const EYE: f32 = 4.2;

/// Web (Paperclip) hold size that makes a painted actor cover exactly what its layer's backplate
/// would at rest (`backplates.js`): same cover fraction `min(0.94, 0.66 / aspect)` (aspect = h/w)
/// and the backplate's perspective compensation undone for the actor's own depth.
pub(super) fn web_actor_hold_size(plane_size: f32, depth: f32, aspect: f32) -> f32 {
    let cover = (0.66 / aspect.max(1e-3)).min(0.94);
    let comp = if depth > 0.0 {
        (EYE + depth * PAGE_WIDE).max(0.4) / EYE
    } else {
        1.0
    };
    plane_size * cover * comp
}

/// Paperclip literal for a JSON value (`f64` Display never uses exponent notation and round-trips exactly).
pub(super) fn pc_literal(v: &Value) -> Option<String> {
    match v {
        Value::Number(n) => {
            let f = n.as_f64().filter(|f| f.is_finite())?;
            Some(if f.fract() == 0.0 && f.abs() < 1e15 {
                format!("{}", f as i64)
            } else {
                format!("{f}")
            })
        }
        Value::String(s) => Some(format!("\"{}\"", s.replace('\\', "/").replace('"', "'"))),
        Value::Bool(b) => Some(b.to_string()),
        Value::Array(items) => {
            let parts: Option<Vec<String>> = items.iter().map(pc_literal).collect();
            Some(format!("[{}]", parts?.join(", ")))
        }
        Value::Null | Value::Object(_) => None,
    }
}

fn pc_args(obj: &Map<String, Value>, skip: &[&str]) -> String {
    obj.iter()
        .filter(|(k, _)| !skip.contains(&k.as_str()))
        .filter_map(|(k, v)| pc_literal(v).map(|lit| format!("{k}: {lit}")))
        .collect::<Vec<_>>()
        .join(", ")
}

/// `Bone(...) { Joint(...) }` lines for a normalized swing array.
pub(super) fn pc_bone_lines(swing: &[Value], indent: &str) -> String {
    let mut out = String::new();
    for bone in swing {
        let Some(obj) = bone.as_object() else { continue };
        let args = pc_args(obj, &["joints"]);
        let joints: Vec<&Map<String, Value>> = obj
            .get("joints")
            .and_then(Value::as_array)
            .map(|arr| arr.iter().filter_map(Value::as_object).collect())
            .unwrap_or_default();
        if joints.is_empty() {
            out.push_str(&format!("{indent}Bone({args})\n"));
        } else {
            out.push_str(&format!("{indent}Bone({args}) {{\n"));
            for j in joints {
                out.push_str(&format!("{indent}  Joint({})\n", pc_args(j, &[])));
            }
            out.push_str(&format!("{indent}}}\n"));
        }
    }
    out
}

/// Public Paperclip component for a rigged painted actor.
pub(super) fn pc_actor_component(
    component: &str,
    paint_key: &str,
    dots: Option<usize>,
    swing: &[Value],
    extra_lines: &str,
) -> String {
    let dots_clause = dots.map(|d| format!(", dots: {d}")).unwrap_or_default();
    format!(
        "public component {component} {{\n  render Entity(kind: \"painting\", painting: \"{paint_key}\"{dots_clause}) {{\n{}{extra_lines}  }}\n}}\n\n",
        pc_bone_lines(swing, "    ")
    )
}

/// Scene hold line for a placed actor, with an optional returning flight `Effect`. `still` marks
/// a calm-scene hold (`still: true`, the hold's `as: "still"` form).
pub(super) fn pc_actor_hold(
    component: &str,
    instance: &str,
    at: [f32; 2],
    size: f32,
    depth: f32,
    travel: Option<([f32; 2], f32)>,
    still: bool,
) -> String {
    let still_clause = if still { ", still: true" } else { "" };
    let head = format!(
        "      {component} {instance}(at: [{}, {}], size: {size:.3}, depth: {depth:.3}{still_clause})",
        fmt_coord(at[0]),
        fmt_coord(at[1])
    );
    match travel {
        Some((mv, dur)) => format!(
            "{head} {{\n        Effect(move: [{}, {}], duration: {dur:.1}, returns: true)\n      }}\n",
            fmt_coord(mv[0]),
            fmt_coord(mv[1])
        ),
        None => format!("{head}\n"),
    }
}

fn fmt_coord(v: f32) -> String {
    if v == 0.0 {
        "0".to_string()
    } else {
        format!("{v:.3}")
    }
}

/// Native `book.json` hold mirroring [`pc_actor_hold`].
pub(super) fn book_actor_hold(
    form: &str,
    at: [f32; 2],
    size: f32,
    depth: f32,
    order: i32,
    travel: Option<([f32; 2], f32)>,
) -> Value {
    let mut hold = json!({ "as": form, "at": at, "depth": depth, "order": order, "size": size, "alpha": 1.0 });
    if let Some((mv, dur)) = travel {
        hold["effects"] = json!([{ "move": mv, "duration": dur, "returns": true }]);
    }
    hold
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_roles_match_before_fuzzy_and_require_numeric_suffix() {
        assert_eq!(exact_peel_role("sky_base_0"), Some("sky_base"));
        assert_eq!(exact_peel_role("clouds_1"), Some("clouds"));
        assert_eq!(exact_peel_role("trunk_6"), Some("trunk"));
        assert_eq!(exact_peel_role("canopy_7"), Some("canopy"));
        assert_eq!(exact_peel_role("tree_6"), Some("tree"));
        assert_eq!(exact_peel_role("character_7"), Some("character"));
        assert_eq!(exact_peel_role("butterfly_9"), Some("butterfly"));
        assert_eq!(exact_peel_role("foreground_10"), Some("foreground"));
        assert_eq!(exact_peel_role("far_2"), Some("far"));
        assert_eq!(exact_peel_role("layer_07_foliage_oak_tree"), None);
        assert_eq!(exact_peel_role("tree_line_far"), None);
        assert_eq!(exact_peel_role("layer-1"), None);
    }

    #[test]
    fn fuzzy_actor_roles_cover_legacy_demo_names() {
        assert_eq!(fuzzy_actor_role("layer_07_foliage_oak_tree"), Some("tree"));
        assert_eq!(fuzzy_actor_role("layer_08_subject_traveler"), Some("character"));
        assert_eq!(fuzzy_actor_role("swallowtail butterfly"), Some("butterfly"));
        assert_eq!(fuzzy_actor_role("far pine trees"), None);
        assert_eq!(fuzzy_actor_role("quiet street"), None);
    }

    #[test]
    fn normalized_swing_emits_valid_bone_and_strict_joint_literals() {
        let swing = normalize_swing(vec![json!({
            "part": "canopy",
            "about": [0.0, -0.25],
            "hinge": [0, 1],
            "angle": 4.5,
            "duration": 3.2,
            "weird-key": 1,
            "meta": { "nested": true },
            "joints": [{ "about": [0.0, -0.5], "angle": 2.25, "late": 0.15, "bogus": 3 }]
        })]);
        assert_eq!(swing.len(), 1);
        assert!(swing[0].get("weird-key").is_none());
        assert!(swing[0].get("meta").is_none());
        assert!(swing[0]["joints"][0].get("bogus").is_none());
        let pc = pc_bone_lines(&swing, "    ");
        let bone_line = pc.lines().next().unwrap();
        assert!(bone_line.starts_with("    Bone(") && bone_line.ends_with(") {"), "{pc}");
        for frag in ["part: \"canopy\"", "about: [0, -0.25]", "hinge: [0, 1]", "angle: 4.5", "duration: 3.2"] {
            assert!(bone_line.contains(frag), "missing {frag} in {pc}");
        }
        let joint_line = pc.lines().nth(1).unwrap().trim();
        assert!(joint_line.starts_with("Joint(") && !joint_line.contains("bogus"), "{pc}");
        for frag in ["about: [0, -0.5]", "angle: 2.25", "late: 0.15"] {
            assert!(joint_line.contains(frag), "missing {frag} in {pc}");
        }
    }
}
