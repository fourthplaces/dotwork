//! Multiplane Brushwork BookDocument, Paperclip `.pc`, and compiled GPU bundle builder.

use std::collections::BTreeMap;

use dotwork_compiler::export::{bundle_for_book, BuildOptions, Container};
use dotwork_brushwork::book::BookDocument;
use dotwork_runtime::schema::Platform;
use serde_json::{json, Map, Value};

use crate::ingest::{
    image_to_brushwork_layers, image_to_brushwork_layers_with_cutout, image_to_brushwork_painting,
};

use super::actors;
use super::recipes::{
    build_ambient_breeze_painting, build_book_look_json, build_butterfly_painting, round_to,
    sanitize_pc_ident, to_pascal_case, CraftRecipe,
};
use super::rig;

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
///   and continuous sky `drift`. Each binds its sampled painting (`painting: "<id>_paint"`, with
///   the painting's `brush` hint); `book.json` holds only the `backplates`, and the native plane
///   entities + nested holds are derived from them by `bundle_for_book`, exactly as a later
///   re-export of the lowered `.pc` derives them.
/// - Living foreground subjects (`N-1`) are rigged as responsive painted `Entity` elements with
///   real GPU wind `Flow(kind: "curl" | "wave")`, `swing`, and synchronized `Effect(move, returns: true)`
///   parallax breathing — plus an `ambient_breeze` sunlit-mote stream.
/// - `layeredManifest` is emitted onto `book.json` so Studio's PipelineStrip exposes every sliced layer.
/// - Explicit actor layers (`tree` / `trunk` / `canopy` / `character` / `bird` / `butterfly`) are
///   rigged with `rig::rig_painting` into dense, stable painted entities (NO plane underneath):
///   the same normalized swing array feeds `forms.main.swing` in the native book and
///   `Bone(...) { Joint(...) }` in `brushwork.pc`. Unriggable actor layers degrade to planes.
#[allow(clippy::too_many_arguments)]
pub(super) fn build_brushwork_book_and_bundle(
    title: &str,
    recipe: &CraftRecipe,
    primary_png: &[u8],
    layers: &[(&str, &str, &[u8], f32, f32)],
    single_cutout_png: Option<&[u8]>,
    use_semantic_fallback: bool,
    wind_override: f32,
    density_override: f32,
    depth_override: f32,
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
    let mut backplate_images: BTreeMap<String, Vec<u8>> = BTreeMap::new();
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
        let mut pc_backplate_entries: Vec<(String, String, Option<String>)> = Vec::new();
        let mut last_mid_parallax: Option<(String, f32, f32, f32)> = None;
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
            let (attached_parent, bp_depth, px, py) = if role == "light" {
                if let Some((parent_id, parent_depth, ppx, ppy)) = &last_mid_parallax {
                    (Some(parent_id.clone()), (parent_depth - 0.005).clamp(-0.08, 0.88), *ppx, *ppy)
                } else {
                    let d = (0.86 - t * 0.90).clamp(-0.08, 0.90);
                    let x = ((0.004 + t * 0.044) * depth_mul).clamp(0.004, 0.056);
                    let y = ((0.001 + t * 0.006) * depth_mul).clamp(0.001, 0.010);
                    (None, d, x, y)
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
                (None, d, x, y)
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

            // The sampled painting the native engine draws for this plane. The plane's painted
            // entity and holds are NOT written here: `bundle_for_book` derives them from the
            // `Backplate` (its `painting:` binding, size, depth, nesting) for the candidate bundle
            // and every later re-export alike, so `.pc` stays the single source of plane structure
            // and Studio's web pass draws the plane once (from its image).
            let bound_painting = match crate::ingest::image_to_layer_painting(layer_bytes, &paint_key, layer_budget) {
                Ok(mut painted_val) => {
                    push_palette(&mut palette, &painted_val);
                    let brush = (actors::layer_brush_factor(role) * recipe.dot_scale).clamp(0.30, 1.2);
                    if let Some(obj) = painted_val.as_object_mut() {
                        obj.insert("brush".to_string(), json!(round_to(brush, 3)));
                    }
                    paintings_map.insert(paint_key.clone(), painted_val);
                    Some(paint_key.clone())
                }
                Err(_) => None,
            };

            // One set of plane values, at the precision the `.pc` writes them, feeds both the
            // book's `backplates` and the `.pc` `Backplate`, so lowering the `.pc` reproduces them.
            let bp_depth = round_to(bp_depth, 3);
            let (px, py) = (round_to(px, 4), round_to(py, 4));
            let parallax_dur = round_to(parallax_dur, 2);
            let drift_x = round_to(drift_x, 4);
            let sway = [round_to(sway[0], 4), round_to(sway[1], 2), round_to(sway[2], 2)];
            let pulse = pulse.map(|p| [round_to(p[0], 2), round_to(p[1], 2), round_to(p[2], 2)]);
            let safe_label = layer_label.replace('"', "'");
            let bp_size = 1.12_f64;
            // Attached lights are nested `Backplate`s at the parent's size (relative 1).
            let pc_bp_size = if attached_parent.is_some() { 1.0 } else { bp_size };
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
            if let Some(ref pid) = attached_parent {
                bp_obj["parent"] = json!(pid);
            }
            if let Some(ref key) = bound_painting {
                bp_obj["painting"] = json!(key);
            }
            backplates_vec.push(bp_obj);
            backplate_images.insert(asset_rel.clone(), layer_bytes.to_vec());
            let drift_clause = if drift_x > 0.0 {
                format!(", drift: [{drift_x}, 0], wrap: true")
            } else {
                String::new()
            };
            let sway_clause = if sway[0] > 0.0001 {
                format!(", sway: [{}, {}, {}]", sway[0], sway[1], sway[2])
            } else {
                String::new()
            };
            let pulse_clause = if let Some(p) = pulse {
                format!(", pulse: [{}, {}, {}]", p[0], p[1], p[2])
            } else {
                String::new()
            };
            let painting_clause = bound_painting
                .as_ref()
                .map(|key| format!(", painting: \"{key}\""))
                .unwrap_or_default();
            let bp_decl = format!(
                "Backplate {clean_id}(id: \"{clean_id}\", label: \"{safe_label}\", role: \"{role}\", imageUrl: \"{asset_rel}\"{painting_clause}, depth: {bp_depth}, size: {pc_bp_size}, parallax: [{px}, {py}], parallaxDuration: {parallax_dur}{drift_clause}{sway_clause}{pulse_clause})"
            );
            pc_backplate_entries.push((clean_id.clone(), bp_decl, attached_parent.clone()));
            let mut layer_entry = json!({
                "id": clean_id,
                "label": safe_label,
                "role": role,
                "depth": bp_depth,
                "renderMode": "plane",
                "url": asset_rel,
            });
            if let Some(ref pid) = attached_parent {
                layer_entry["parent"] = json!(pid);
            }
            manifest_layers.push(layer_entry);
        }
        // Emit native nested `Backplate` hierarchy in `.pc` (attached lights nested inside their parent plane).
        // `pc_order` is the order lowering that `.pc` lists the plates in (each root, then its children).
        let mut pc_order: Vec<&str> = Vec::with_capacity(pc_backplate_entries.len());
        for (bp_id, bp_decl, parent_id) in &pc_backplate_entries {
            if parent_id.is_some() {
                continue;
            }
            pc_order.push(bp_id.as_str());
            let children: Vec<(&str, &str)> = pc_backplate_entries
                .iter()
                .filter(|(_, _, pid)| pid.as_deref() == Some(bp_id.as_str()))
                .map(|(id, decl, _)| (id.as_str(), decl.as_str()))
                .collect();
            if children.is_empty() {
                pc_backplate_lines.push_str(&format!("    {bp_decl}\n"));
            } else {
                pc_backplate_lines.push_str(&format!("    {bp_decl} {{\n"));
                for (ch_id, ch) in children {
                    pc_order.push(ch_id);
                    pc_backplate_lines.push_str(&format!("      {ch}\n"));
                }
                pc_backplate_lines.push_str("    }\n");
            }
        }
        // Same plate order in `book.json` as in the lowered `.pc`, so derived plane `order`s match.
        backplates_vec.sort_by_key(|bp| {
            let id = bp.get("id").and_then(Value::as_str).unwrap_or_default();
            pc_order.iter().position(|p| *p == id).unwrap_or(usize::MAX)
        });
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

    let look_json = build_book_look_json(recipe, paper_override, bristles_override);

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

    // Canonical GPU bundle path: compiles Metal MSL (iOS/macOS) + WebGL2 + WebGPU passes
    // and embeds every sliced backplate image as a content-addressed chunk so previews never 404!
    let build_opts = BuildOptions {
        platforms: vec![Platform::Web, Platform::Ios],
        ..BuildOptions::default()
    };
    let mut packed = bundle_for_book(&book, "brushwork-candidate", &build_opts)
        .map_err(|e| format!("compile brushwork GPU bundle: {e}"))?;
    if !backplate_images.is_empty() {
        let mut keys: BTreeMap<&str, String> = BTreeMap::new();
        for (raw, bytes) in &backplate_images {
            if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
                keys.insert(raw.as_str(), packed.add_asset("image/png", bytes.clone(), None, None));
            } else if bytes.starts_with(b"\xff\xd8\xff") {
                keys.insert(raw.as_str(), packed.add_asset("image/jpeg", bytes.clone(), None, None));
            } else if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
                keys.insert(raw.as_str(), packed.add_asset("image/webp", bytes.clone(), None, None));
            }
        }
        if let Some(plates) = packed
            .bundle
            .skin
            .book
            .as_mut()
            .and_then(|b| b.get_mut("backplates"))
            .and_then(Value::as_array_mut)
        {
            for plate in plates.iter_mut() {
                let raw_ref = plate
                    .get("asset")
                    .and_then(Value::as_str)
                    .or_else(|| plate.get("imageUrl").and_then(Value::as_str));
                let Some(key) = raw_ref.and_then(|raw| keys.get(raw)).cloned() else {
                    continue;
                };
                if let Some(obj) = plate.as_object_mut() {
                    obj.insert("asset".to_string(), Value::String(key.clone()));
                    obj.insert("imageUrl".to_string(), Value::String(key));
                }
            }
        }
        packed.rehash_skin();
    }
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
    let paper_val = look_json.get("paper").and_then(Value::as_f64).unwrap_or(recipe.paper as f64);
    let bristle_val = look_json.get("bristle").and_then(Value::as_f64).unwrap_or(recipe.bristle as f64);
    pc_files.insert(
        "brushwork.pc".to_string(),
        format!(
            "target dotwork/brushwork\n\n{pc_component_defs}public component LivingStudy {{\n  render Book(name: \"{safe_title}\") {{\n    style {{\n      ground: {}\n      paper: {:.2}\n      relief: {:.2}\n      bristle: {:.2}\n      matte: {:.2}\n      glow: {:.2}\n      saturation: {:.2}\n    }}\n{pc_backplate_lines}    Scene living(name: \"living\") {{\n{pc_living_holds}    }}\n    Scene calm(name: \"calm\") {{\n{pc_calm_holds}    }}\n  }}\n}}\n",
            recipe.bg_hex,
            paper_val,
            recipe.relief,
            bristle_val,
            recipe.matte,
            recipe.glow,
            recipe.saturation
        ),
    );

    Ok(BrushworkBuild {
        book_json,
        gpu_bundle: gpu_bundle_bytes,
        pc_files,
        rigged_actors,
    })
}

/// Compiled outputs of [`build_brushwork_book_and_bundle`].
pub(super) struct BrushworkBuild {
    pub(super) book_json: Vec<u8>,
    pub(super) gpu_bundle: Vec<u8>,
    pub(super) pc_files: BTreeMap<String, String>,
    /// Entity ids rendered as rigged living actors (peeled actors + shared-rig meadow butterflies).
    pub(super) rigged_actors: Vec<String>,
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

