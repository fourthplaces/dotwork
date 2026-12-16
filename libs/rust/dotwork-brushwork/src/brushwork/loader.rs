//! Brushwork book JSON / `.dwpt` binary decoding, procedural clouds, and recursive hold loading.

use serde_json::{Map, Value};

use super::bones::decode_swing;
use super::fields::{synthesize_procedural_cloud, FlowOp, MaterialProfile, ThreadSpec};
use super::flight::FlightTrack;
use super::layer_motion::LayerMotion;
use super::looks::{parse_color_value, resolve_book_look};
use super::passage::{self, Choice, Passages};
use super::path::FlowPath;
use super::schema::{RawBook, RawEntity, RawForm, RawHold, RawRuns, RawScene};
use super::stream::Streams;
use super::stroke_motion::{AuthoredStrokes, StrokeControls};
use super::transition::{TransitionSettings, WindField};
use super::{
    compare_holds, pack_params_full, BrushworkEngine, BrushworkEntityBounds,
    BrushworkEntityOverride, EntityDef, EntityForm, PaintedCloud, PrevPositionSlot, RoleRemapTable,
    RunMotion, SceneDef, SceneHold, BRUSHWORK_INSTANCE_STRIDE_BYTES, MAX_HOLD_EFFECTS,
    MAX_THREAD_FOLLOWS,
};

impl BrushworkEngine {
    /// Decodes a Brushwork `book.json` (`skin.book`) byte slice into an executable engine.
    pub fn from_book_json_bytes(book_bytes: &[u8], max_instances: usize) -> Result<Self, String> {
        let text = std::str::from_utf8(book_bytes)
            .map_err(|e| format!("Invalid Brushwork book UTF-8: {e}"))?;
        let root: Value = serde_json::from_str(text)
            .map_err(|e| format!("Invalid Brushwork book JSON: {e}"))?;
        Self::from_book_value(&root, max_instances)
    }

    /// Decodes a parsed Brushwork `book` JSON [`Value`] without external binary assets.
    pub fn from_book_value(root: &Value, max_instances: usize) -> Result<Self, String> {
        Self::from_book_with_assets(root, |_| None, max_instances)
    }

    /// Decodes a Brushwork `book.json` (`skin.book`) byte slice with an external binary asset
    /// resolver (used to resolve `dwpt/v1` `.dwpt` painting chunks from `.dotwork` bundles).
    pub fn from_book_json_bytes_with_assets<'a>(
        book_bytes: &[u8],
        resolve_asset: impl Fn(&str) -> Option<&'a [u8]>,
        max_instances: usize,
    ) -> Result<Self, String> {
        let text = std::str::from_utf8(book_bytes)
            .map_err(|e| format!("Invalid Brushwork book UTF-8: {e}"))?;
        let root: Value = serde_json::from_str(text)
            .map_err(|e| format!("Invalid Brushwork book JSON: {e}"))?;
        Self::from_book_with_assets(&root, resolve_asset, max_instances)
    }

    /// Decodes a parsed Brushwork `book` JSON [`Value`], resolving any `dwpt/v1` painting refs
    /// through `resolve_asset` directly into `PaintedCloud` SoA arrays.
    pub fn from_book_with_assets<'a>(
        root: &Value,
        resolve_asset: impl Fn(&str) -> Option<&'a [u8]>,
        max_instances: usize,
    ) -> Result<Self, String> {
        let Some(obj) = root.as_object() else {
            return Err("Brushwork book JSON must be an object.".to_string());
        };
        let raw_book = RawBook::from_map(obj);
        let max_instances = max_instances.max(1024);

        let mut ground = [0.055_f32, 0.071, 0.110];
        if let Some(hex) = raw_book
            .palette
            .and_then(Value::as_object)
            .and_then(|p| p.get("ground"))
            .and_then(Value::as_str)
            .or_else(|| raw_book.ground.and_then(Value::as_str))
            .or_else(|| raw_book.bg.and_then(Value::as_str))
        {
            ground = parse_hex_color(hex);
        }

        // 1. Decode paintings into compact SoA vectors indexed by `usize`.
        let mut paintings: Vec<PaintedCloud> = Vec::new();
        let mut painting_names: Vec<&str> = Vec::new();
        let mut painting_parts: Vec<Vec<String>> = Vec::new();

        if let Some(raw_paintings) = raw_book.paintings.and_then(Value::as_object) {
            for (key, val) in raw_paintings {
                if let Some(asset_key) = crate::dwpt::dwpt_ref_asset(val) {
                    let bytes = resolve_asset(asset_key).ok_or_else(|| {
                        format!("Painting `{key}` references missing DWPT asset `{asset_key}`.")
                    })?;
                    let decoded = crate::dwpt::decode_dwpt(bytes)
                        .map_err(|e| format!("Painting `{key}` DWPT decode failed: {e}"))?;
                    if decoded.x.is_empty() || decoded.x.len() != decoded.y.len() {
                        continue;
                    }
                    let width = decoded.width.max(1.0);
                    let height = decoded.height.max(1.0);
                    let aspect = height / width;
                    let pal_rgb: Vec<[f32; 3]> = if decoded.palette.is_empty() {
                        vec![[0.9, 0.9, 0.9]]
                    } else {
                        decoded.palette.iter().map(|s| parse_hex_color(s)).collect()
                    };
                    let n = decoded.x.len();
                    let mut ux = Vec::with_capacity(n);
                    let mut uy = Vec::with_capacity(n);
                    let mut uz = Vec::with_capacity(n);
                    let mut r_arr = Vec::with_capacity(n);
                    let mut g_arr = Vec::with_capacity(n);
                    let mut b_arr = Vec::with_capacity(n);
                    let mut a_arr = Vec::with_capacity(n);
                    let mut part_arr = Vec::with_capacity(n);
                    let mut angle_arr = Vec::with_capacity(n);
                    let mut elong_arr = Vec::with_capacity(n);
                    let mut size_arr = Vec::with_capacity(n);
                    let mut seed_arr = Vec::with_capacity(n);
                    let mut colour_arr = Vec::with_capacity(n);

                    for i in 0..n {
                        ux.push(decoded.x[i] / width - 0.5);
                        uy.push((decoded.y[i] / height - 0.5) * aspect);
                        let z_px = decoded
                            .z
                            .as_ref()
                            .and_then(|v| v.get(i).copied())
                            .filter(|v| v.is_finite())
                            .unwrap_or(0.0);
                        uz.push(z_px / width);

                        let ci = decoded
                            .c
                            .as_ref()
                            .and_then(|v| v.get(i).copied())
                            .map(usize::from)
                            .unwrap_or(0)
                            .min(pal_rgb.len() - 1);
                        let rgb = pal_rgb[ci];
                        colour_arr.push(ci.min(usize::from(u16::MAX)) as u16);
                        r_arr.push((rgb[0] * 255.0).round().clamp(0.0, 255.0) as u8);
                        g_arr.push((rgb[1] * 255.0).round().clamp(0.0, 255.0) as u8);
                        b_arr.push((rgb[2] * 255.0).round().clamp(0.0, 255.0) as u8);

                        let dot_o = decoded
                            .o
                            .as_ref()
                            .and_then(|v| v.get(i).copied())
                            .filter(|v| v.is_finite())
                            .map(|v| v.clamp(0.0, 1.0))
                            .unwrap_or(1.0);
                        a_arr.push((232.0 * dot_o).round().clamp(0.0, 255.0) as u8);

                        let p_idx = decoded
                            .p
                            .as_ref()
                            .and_then(|v| v.get(i).copied())
                            .unwrap_or(-1);
                        part_arr.push(p_idx);

                        let ang_byte = decoded
                            .a
                            .as_ref()
                            .and_then(|v| v.get(i).copied())
                            .map(|deg| {
                                let d = deg.rem_euclid(180.0) / 180.0;
                                (d * 255.0).round().clamp(0.0, 255.0) as u8
                            })
                            .unwrap_or(0);
                        angle_arr.push(ang_byte);

                        let elong_byte = decoded
                            .rl
                            .as_ref()
                            .and_then(|v| v.get(i).copied())
                            .map(|rl| {
                                let v = (rl / 28.0).clamp(0.0, 1.0);
                                (v * 255.0).round().clamp(0.0, 255.0) as u8
                            })
                            .unwrap_or(90);
                        elong_arr.push(elong_byte);

                        let sz = decoded
                            .w
                            .as_ref()
                            .and_then(|v| v.get(i).copied())
                            .map(|wv| (0.65 + (wv / 160.0) * 0.7).clamp(0.55, 1.8))
                            .unwrap_or(1.0);
                        let dot_s = decoded
                            .s
                            .as_ref()
                            .and_then(|v| v.get(i).copied())
                            .filter(|v| v.is_finite())
                            .map(|v| v.clamp(0.0, 16.0))
                            .unwrap_or(1.0);
                        size_arr.push(sz * dot_s);

                        let h = (i as u32).wrapping_mul(2_654_435_761);
                        seed_arr.push(((h >> 24) & 0xFF) as u8);
                    }

                    let strokes = match decoded.strokes {
                        None => None,
                        Some(ref rows) => Some(AuthoredStrokes::from_rows(key, rows, n)?),
                    };

                    painting_names.push(key.as_str());
                    painting_parts.push(decoded.parts);
                    paintings.push(PaintedCloud {
                        aspect,
                        count: n,
                        ux,
                        uy,
                        uz,
                        r: r_arr,
                        g: g_arr,
                        b: b_arr,
                        a: a_arr,
                        part: part_arr,
                        angle_byte: angle_arr,
                        elong_byte: elong_arr,
                        size_scale: size_arr,
                        seed_byte: seed_arr,
                        colour_idx: colour_arr,
                        strokes,
                    });
                    continue;
                }

                let Some(p_obj) = val.as_object() else { continue };
                let Some(xs) = p_obj.get("x").and_then(Value::as_array) else { continue };
                let Some(ys) = p_obj.get("y").and_then(Value::as_array) else { continue };
                if xs.is_empty() || xs.len() != ys.len() {
                    continue;
                }
                let width = num_f32(p_obj.get("width"), 640.0).max(1.0);
                let height = num_f32(p_obj.get("height"), 480.0).max(1.0);
                let aspect = height / width;

                let pal_rgb: Vec<[f32; 3]> = p_obj
                    .get("palette")
                    .and_then(Value::as_array)
                    .map(|arr| {
                        arr.iter()
                            .filter_map(Value::as_str)
                            .map(parse_hex_color)
                            .collect()
                    })
                    .filter(|v: &Vec<[f32; 3]>| !v.is_empty())
                    .unwrap_or_else(|| vec![[0.9, 0.9, 0.9]]);

                let parts_list: Vec<String> = p_obj
                    .get("parts")
                    .and_then(Value::as_array)
                    .map(|arr| arr.iter().filter_map(Value::as_str).map(ToOwned::to_owned).collect())
                    .unwrap_or_default();

                let zs = p_obj.get("z").and_then(Value::as_array);
                let cs = p_obj.get("c").and_then(Value::as_array);
                let ps = p_obj.get("p").and_then(Value::as_array);
                let angles = p_obj.get("a").and_then(Value::as_array);
                let ws = p_obj.get("w").and_then(Value::as_array);
                let rls = p_obj.get("rl").and_then(Value::as_array);
                // Web `scaleOfDot` / `alphaOfDot`: per-dot thickness (`s`) and opacity (`o`), both 1
                // when unsaid. A missing, non-numeric or non-finite entry is 1; `s` is clamped to
                // [0, 16] and `o` to [0, 1], so a bad value can never blow up or invert a stroke.
                let scales = p_obj.get("s").and_then(Value::as_array);
                let opacities = p_obj.get("o").and_then(Value::as_array);

                let n = xs.len();
                let mut ux = Vec::with_capacity(n);
                let mut uy = Vec::with_capacity(n);
                let mut uz = Vec::with_capacity(n);
                let mut r_arr = Vec::with_capacity(n);
                let mut g_arr = Vec::with_capacity(n);
                let mut b_arr = Vec::with_capacity(n);
                let mut a_arr = Vec::with_capacity(n);
                let mut part_arr = Vec::with_capacity(n);
                let mut angle_arr = Vec::with_capacity(n);
                let mut elong_arr = Vec::with_capacity(n);
                let mut size_arr = Vec::with_capacity(n);
                let mut seed_arr = Vec::with_capacity(n);
                let mut colour_arr = Vec::with_capacity(n);

                for i in 0..n {
                    let x_px = xs[i].as_f64().unwrap_or(0.0) as f32;
                    let y_px = ys[i].as_f64().unwrap_or(0.0) as f32;
                    let z_px = zs
                        .and_then(|arr| arr.get(i))
                        .and_then(Value::as_f64)
                        .filter(|v| v.is_finite())
                        .unwrap_or(0.0) as f32;
                    ux.push(x_px / width - 0.5);
                    uy.push((y_px / height - 0.5) * aspect);
                    uz.push(z_px / width);

                    let ci = cs
                        .and_then(|arr| arr.get(i))
                        .and_then(Value::as_i64)
                        .unwrap_or(0)
                        .clamp(0, (pal_rgb.len() - 1) as i64) as usize;
                    let rgb = pal_rgb[ci];
                    colour_arr.push(ci.min(usize::from(u16::MAX)) as u16);
                    r_arr.push((rgb[0] * 255.0).round().clamp(0.0, 255.0) as u8);
                    g_arr.push((rgb[1] * 255.0).round().clamp(0.0, 255.0) as u8);
                    b_arr.push((rgb[2] * 255.0).round().clamp(0.0, 255.0) as u8);
                    // `232 * 1.0` rounds to exactly 232: an unsaid `o` keeps the legacy byte.
                    let dot_o = per_dot_multiplier(opacities, i, 1.0);
                    a_arr.push((232.0 * dot_o).round().clamp(0.0, 255.0) as u8);

                    // A dot's part: an integral index (`2` or `2.0`, as web `===` compares). A
                    // missing, fractional or out-of-range one is no part (-1), never an alias of
                    // part 0 or a wrapped index, so no part swing can carry it.
                    let p_idx = ps
                        .and_then(|arr| arr.get(i))
                        .and_then(|v| {
                            v.as_i64().or_else(|| {
                                v.as_f64().filter(|f| f.fract() == 0.0 && f.abs() <= 32_767.0).map(|f| f as i64)
                            })
                        })
                        .and_then(|v| i16::try_from(v).ok())
                        .unwrap_or(-1);
                    part_arr.push(p_idx);

                    let ang_byte = angles
                        .and_then(|arr| arr.get(i))
                        .and_then(Value::as_f64)
                        .map(|deg| {
                            let d = (deg as f32).rem_euclid(180.0) / 180.0;
                            (d * 255.0).round().clamp(0.0, 255.0) as u8
                        })
                        .unwrap_or(0);
                    angle_arr.push(ang_byte);

                    let elong_byte = rls
                        .and_then(|arr| arr.get(i))
                        .and_then(Value::as_f64)
                        .map(|rl| {
                            let v = (rl as f32 / 28.0).clamp(0.0, 1.0);
                            (v * 255.0).round().clamp(0.0, 255.0) as u8
                        })
                        .unwrap_or(90);
                    elong_arr.push(elong_byte);

                    let sz = ws
                        .and_then(|arr| arr.get(i))
                        .and_then(Value::as_f64)
                        .map(|wv| (0.65 + (wv as f32 / 160.0) * 0.7).clamp(0.55, 1.8))
                        .unwrap_or(1.0);
                    // `sz * 1.0` is exactly `sz`: an unsaid `s` keeps the legacy scale.
                    size_arr.push(sz * per_dot_multiplier(scales, i, 16.0));

                    let h = (i as u32).wrapping_mul(2_654_435_761);
                    seed_arr.push(((h >> 24) & 0xFF) as u8);
                }

                let strokes = match p_obj.get("strokes") {
                    None | Some(Value::Null) => None,
                    Some(raw) => Some(AuthoredStrokes::decode(key, raw, n)?),
                };

                painting_names.push(key.as_str());
                painting_parts.push(parts_list);
                paintings.push(PaintedCloud {
                    aspect,
                    count: n,
                    ux,
                    uy,
                    uz,
                    r: r_arr,
                    g: g_arr,
                    b: b_arr,
                    a: a_arr,
                    part: part_arr,
                    angle_byte: angle_arr,
                    elong_byte: elong_arr,
                    size_scale: size_arr,
                    seed_byte: seed_arr,
                    colour_idx: colour_arr,
                    strokes,
                });
            }
        }

        // 2. Decode entities and forms into dense `usize`-indexed arrays, pre-allocating previous-position slots.
        //    These are definitions; the engine's entities are the instances built from them below.
        let mut defs: Vec<EntityDef> = Vec::new();
        let mut entity_names: Vec<&str> = Vec::new();
        let mut entity_form_maps: Vec<(Vec<&str>, usize)> = Vec::new();
        let mut def_palettes: Vec<Vec<Option<[u8; 3]>>> = Vec::new();

        let reachable = super::looks::reachable_entity_forms(root);
        if let Some(raw_entities) = raw_book.entities.and_then(Value::as_object) {
            for (eid, val) in raw_entities {
                let Some(e_obj) = val.as_object() else { continue };
                let raw_ent = RawEntity::from_map(e_obj);
                let brush = num_f32(raw_ent.brush, 0.5);
                let mut forms: Vec<EntityForm> = Vec::new();
                let mut form_names: Vec<&str> = Vec::new();
                let mut default_form_idx = 0usize;

                if let Some(raw_forms) = raw_ent.forms.and_then(Value::as_object) {
                    let entity_dots = raw_ent
                        .dots
                        .and_then(|v| {
                            v.as_u64().or_else(|| {
                                v.as_f64()
                                    .filter(|f| f.is_finite() && *f >= 1.0)
                                    .map(|f| f.round() as u64)
                            })
                        })
                        .map(|d| d as usize)
                        .unwrap_or(256);
                    for (fname, fval) in raw_forms {
                        let Some(f_obj) = fval.as_object() else { continue };
                        let raw_form = RawForm::from_map(f_obj);
                        let is_reachable = reachable.contains(eid, fname);
                        let painting_idx = if let Some(painting_key) =
                            raw_form.painting.and_then(Value::as_str)
                        {
                            painting_names.iter().position(|&k| k == painting_key)
                        } else if let Some(proc_spec) =
                            raw_form.painting.and_then(Value::as_object)
                        {
                            // Synthesize supported procedural shapes even for initially-hidden holds so
                            // live `visible: true` preview draws immediately; only suppress unsupported
                            // shape errors when the form is unreachable (matching `native_gaps()`).
                            let synth = match synthesize_procedural_cloud(proc_spec, entity_dots, parse_hex_color) {
                                Ok(opt) => opt,
                                Err(_) if !is_reachable => None,
                                Err(e) => return Err(e),
                            };
                            synth.map(|pc| {
                                    let idx = paintings.len();
                                    let count = pc.ux.len();
                                    painting_names.push("");
                                    painting_parts.push(Vec::new());
                                    paintings.push(PaintedCloud {
                                        aspect: pc.aspect,
                                        count,
                                        ux: pc.ux,
                                        uy: pc.uy,
                                        uz: pc.uz,
                                        r: pc.r,
                                        g: pc.g,
                                        b: pc.b,
                                        a: pc.a,
                                        part: vec![-1; count],
                                        angle_byte: pc.angle_byte,
                                        elong_byte: pc.elong_byte,
                                        size_scale: pc.size_scale,
                                        seed_byte: pc.seed_byte,
                                        colour_idx: pc.colour_idx,
                                        strokes: None,
                                    });
                                    idx
                                })
                        } else {
                            None
                        };
                        let p_parts = painting_idx.map(|p_idx| &painting_parts[p_idx]);

                        let mut swings = Vec::new();
                        if let Some(raw_swings) = raw_form.swing.and_then(Value::as_array) {
                            for sw in raw_swings {
                                let Some(sw_obj) = sw.as_object() else { continue };
                                if let Some(swing) = decode_swing(sw_obj, p_parts.map(Vec::as_slice)) {
                                    swings.push(swing);
                                }
                            }
                        }

                        let runs = raw_form
                            .runs
                            .and_then(Value::as_object)
                            .map(RawRuns::from_map)
                            .map(|r| {
                                let by = r.by.and_then(Value::as_array);
                                RunMotion {
                                    by_x: by.and_then(|a| a.first()).and_then(Value::as_f64).unwrap_or(-1.0) as f32,
                                    by_y: by.and_then(|a| a.get(1)).and_then(Value::as_f64).unwrap_or(0.0) as f32,
                                    speed: num_f32(r.speed, 0.01),
                                    round: r.round.and_then(Value::as_bool).unwrap_or(false),
                                }
                            });

                        let raw_arrows = raw_form.arrows.and_then(Value::as_array);
                        let streams = raw_arrows.zip(painting_idx.map(|p| &paintings[p])).and_then(|(list, cloud)| {
                            Streams::from_arrows(list, &cloud.ux, &cloud.uy, cloud.strokes.is_none())
                        });
                        let flow = raw_arrows.and_then(|list| FlowPath::from_arrows(list));

                        let flows: Vec<FlowOp> = raw_form
                            .flows
                            .or(raw_ent.flows)
                            .and_then(Value::as_array)
                            .map(|arr| {
                                arr.iter()
                                    .filter_map(Value::as_object)
                                    .filter_map(FlowOp::decode)
                                    .collect()
                            })
                            .unwrap_or_default();
                        let material = MaterialProfile::decode(&raw_ent, &raw_form);
                        let thread = ThreadSpec::decode(&raw_ent, &raw_form, parse_hex_color);

                        let f_idx = forms.len();
                        if f_idx == 0 || fname == "main" {
                            default_form_idx = f_idx;
                        }
                        form_names.push(fname.as_str());
                        forms.push(EntityForm {
                            brush_scale: brush,
                            palette: hex_palette(raw_form.palette),
                            painting_idx,
                            // Slots are per instance, allocated once the instances are known.
                            prev_slot_idx: None,
                            swings,
                            runs,
                            streams,
                            flow,
                            flows,
                            material,
                            thread,
                        });
                    }
                }

                entity_names.push(eid.as_str());
                entity_form_maps.push((form_names, default_form_idx));
                def_palettes.push(hex_palette(raw_ent.palette));
                defs.push(EntityDef {
                    id: eid.clone(),
                    forms,
                    layer_motion: None,
                });
            }
        }

        // Instances: one per definition (a legacy book stops here, unchanged); scene holds add one
        // per new hold key and append each further definition (`of`) an instance is held as.
        // `segments[instance]` lists `(definition, first form)`, so a hold's `as` resolves only
        // within the definition that hold names, never another's.
        let mut entities: Vec<EntityDef> = defs.clone();
        let mut segments: Vec<Vec<(usize, usize)>> = (0..defs.len()).map(|d| vec![(d, 0)]).collect();
        let mut palettes: Vec<Vec<Option<[u8; 3]>>> = Vec::new();

        // 3. Decode scenes using purely generic painter's order:
        //    depth descending (farthest first) -> explicit `order` ascending -> size descending (broader backdrop behind smaller subject) -> entity_idx.
        let mut scenes = Vec::new();
        let changes = raw_book.changes.and_then(Value::as_object);
        let raw_defs = raw_book.entities.and_then(Value::as_object);
        if let Some(raw_scenes) = raw_book.scenes.and_then(Value::as_array) {
            for (idx, sc) in raw_scenes.iter().enumerate() {
                let Some(sc_obj) = sc.as_object() else { continue };
                let raw_sc = RawScene::from_map(sc_obj);
                let name = raw_sc
                    .name
                    .and_then(Value::as_str)
                    .map(str::to_string)
                    .unwrap_or_else(|| format!("scene-{idx}"));
                let sc_ground = raw_sc
                    .ground
                    .or(raw_sc.bg)
                    .and_then(parse_color_value);
                let mut holds = Vec::new();
                if let Some(raw_holds) = raw_sc.holds.and_then(Value::as_object) {
                    #[derive(Clone, Copy)]
                    struct ParentHoldFrame {
                        entity_idx: usize,
                        at_x: f32,
                        at_y: f32,
                        size: f32,
                        depth: f32,
                        alpha: f32,
                        effects: [[f32; 4]; MAX_HOLD_EFFECTS],
                        effect_len: usize,
                    }
                    #[allow(clippy::too_many_arguments)]
                    fn decode_holds_recursive(
                        raw_holds: &serde_json::Map<String, Value>,
                        parent: Option<ParentHoldFrame>,
                        entity_names: &[&str],
                        defs: &[EntityDef],
                        def_palettes: &[Vec<Option<[u8; 3]>>],
                        entity_form_maps: &[(Vec<&str>, usize)],
                        raw_defs: Option<&serde_json::Map<String, Value>>,
                        entities: &mut Vec<EntityDef>,
                        segments: &mut Vec<Vec<(usize, usize)>>,
                        palettes: &mut Vec<Vec<Option<[u8; 3]>>>,
                        holds: &mut Vec<SceneHold>,
                    ) {
                        for (eid, hval) in raw_holds {
                            let Some(h_obj) = hval.as_object() else { continue };
                            let raw_hold = RawHold::from_map(h_obj);
                            let def_name = raw_hold.of.and_then(Value::as_str).unwrap_or(eid.as_str());
                            let Some(def_idx) = entity_names.iter().position(|&k| k == def_name) else { continue };
                            if defs[def_idx].forms.is_empty() {
                                continue;
                            }
                            let entity_idx = match entities.iter().position(|e| e.id == *eid) {
                                Some(idx) => idx,
                                None => {
                                    entities.push(EntityDef { id: eid.clone(), forms: Vec::new(), layer_motion: None });
                                    segments.push(Vec::new());
                                    entities.len() - 1
                                }
                            };
                            let form_offset = match segments[entity_idx].iter().find(|&&(d, _)| d == def_idx) {
                                Some(&(_, offset)) => offset,
                                None => {
                                    let offset = entities[entity_idx].forms.len();
                                    let def_forms = defs[def_idx].forms.clone();
                                    entities[entity_idx].forms.extend(def_forms);
                                    segments[entity_idx].push((def_idx, offset));
                                    offset
                                }
                            };
                            let at = raw_hold.at.and_then(Value::as_array);
                            let local_x = at.and_then(|a| a.first()).and_then(Value::as_f64).unwrap_or(0.0) as f32;
                            let local_y = at.and_then(|a| a.get(1)).and_then(Value::as_f64).unwrap_or(0.0) as f32;
                            let local_size = num_f32(raw_hold.size, 1.0);
                            let explicit_depth = raw_hold.depth.and_then(Value::as_f64).map(|v| v as f32);
                            let (world_x, world_y, world_size, world_depth, share) = match parent {
                                Some(p) => (
                                    p.at_x + local_x * p.size,
                                    p.at_y + local_y * p.size,
                                    local_size * p.size,
                                    // Explicit `depth` on a nested child is independent world depth;
                                    // omitted `depth` rides slightly nearer than its parent.
                                    explicit_depth.unwrap_or(p.depth - 0.005),
                                    p.size,
                                ),
                                None => (
                                    local_x,
                                    local_y,
                                    local_size,
                                    explicit_depth.unwrap_or(0.0),
                                    1.0,
                                ),
                            };
                            let (ref form_names, default_form_idx) = entity_form_maps[def_idx];
                            let form_name = raw_hold.as_form.and_then(Value::as_str).unwrap_or("main");
                            let local_form = form_names.iter().position(|&k| k == form_name).unwrap_or(default_form_idx);
                            let form_idx = form_offset + local_form;
                            let palette = resolve_palette(
                                palettes,
                                &[
                                    hex_palette(raw_hold.palette).as_slice(),
                                    defs[def_idx].forms[local_form].palette.as_slice(),
                                    def_palettes[def_idx].as_slice(),
                                ],
                            );
                            let turn = decode_hold_turn(raw_hold.turn);
                            let order = raw_hold.order.and_then(Value::as_i64).unwrap_or(0) as i32;
                            let (own_effects, own_len) = decode_hold_effects(raw_hold.effects);
                            let mut effects = [[0.0_f32; 4]; MAX_HOLD_EFFECTS];
                            let mut effect_len = 0usize;
                            if let Some(p) = parent {
                                for i in 0..p.effect_len.min(MAX_HOLD_EFFECTS) {
                                    effects[effect_len] = p.effects[i];
                                    effect_len += 1;
                                }
                            }
                            for i in 0..own_len {
                                if effect_len >= MAX_HOLD_EFFECTS {
                                    break;
                                }
                                let e = own_effects[i];
                                effects[effect_len] = [e[0] * share, e[1] * share, e[2] * share, e[3]];
                                effect_len += 1;
                            }
                            let brush_override = raw_hold
                                .brush
                                .and_then(Value::as_f64)
                                .filter(|v| v.is_finite())
                                .map(|v| (v as f32).clamp(0.0, 2.0));
                            let dots_override = raw_hold
                                .dots
                                .and_then(Value::as_f64)
                                .filter(|v| v.is_finite() && *v >= 1.0)
                                .map(|v| v.round() as usize);
                            let authored_alpha = num_f32(raw_hold.alpha, 1.0);
                            let own_alpha = if raw_hold.visible.and_then(Value::as_bool) == Some(false) {
                                0.0
                            } else {
                                authored_alpha
                            };
                            let world_alpha = (own_alpha * parent.map_or(1.0, |p| p.alpha)).clamp(0.0, 1.0);
                            holds.push(SceneHold {
                                entity_idx,
                                parent_entity_idx: parent.map(|p| p.entity_idx),
                                form_idx,
                                order,
                                at_x: world_x,
                                at_y: world_y,
                                size: world_size,
                                depth: world_depth,
                                has_explicit_depth: explicit_depth.is_some(),
                                alpha: world_alpha,
                                own_alpha: own_alpha.clamp(0.0, 1.0),
                                follows: [0; MAX_THREAD_FOLLOWS],
                                follows_len: 0,
                                effects,
                                effect_len,
                                palette,
                                turn,
                                rules: passage::hold_rules(
                                    raw_hold.transition,
                                    raw_defs
                                        .and_then(|d| d.get(def_name))
                                        .and_then(Value::as_object)
                                        .and_then(|d| RawEntity::from_map(d).transition),
                                ),
                                brush_override,
                                dots_override,
                            });
                            if let Some(children) = raw_hold.children.and_then(Value::as_object) {
                                decode_holds_recursive(
                                    children,
                                    Some(ParentHoldFrame {
                                        entity_idx,
                                        at_x: world_x,
                                        at_y: world_y,
                                        size: world_size,
                                        depth: world_depth,
                                        alpha: world_alpha,
                                        effects,
                                        effect_len,
                                    }),
                                    entity_names,
                                    defs,
                                    def_palettes,
                                    entity_form_maps,
                                    raw_defs,
                                    entities,
                                    segments,
                                    palettes,
                                    holds,
                                );
                            }
                        }
                    }
                    decode_holds_recursive(
                        raw_holds,
                        None,
                        &entity_names,
                        &defs,
                        &def_palettes,
                        &entity_form_maps,
                        raw_defs,
                        &mut entities,
                        &mut segments,
                        &mut palettes,
                        &mut holds,
                    );
                    // Resolve live 3D `Thread` `follows` anchor ids to dense entity indices.
                    fn resolve_follows_recursive(
                        holds_map: &Map<String, Value>,
                        entities: &[EntityDef],
                        holds: &mut [SceneHold],
                    ) {
                        for (hk, hval) in holds_map {
                            let Some(hobj) = hval.as_object() else { continue };
                            let raw_hold = RawHold::from_map(hobj);
                            if let Some(arr) = raw_hold.follows.and_then(Value::as_array) {
                                if let Some(ent_idx) = entities.iter().position(|e| e.id == *hk) {
                                    if let Some(sh) = holds.iter_mut().find(|h| h.entity_idx == ent_idx) {
                                        let mut len = 0usize;
                                        for item in arr {
                                            if len >= MAX_THREAD_FOLLOWS {
                                                break;
                                            }
                                            if let Some(target_id) = item.as_str() {
                                                if let Some(t_idx) =
                                                    entities.iter().position(|e| e.id == target_id)
                                                {
                                                    if let Ok(u) = u16::try_from(t_idx) {
                                                        sh.follows[len] = u;
                                                        len += 1;
                                                    }
                                                }
                                            }
                                        }
                                        sh.follows_len = len as u8;
                                    }
                                }
                            }
                            if let Some(ch) = raw_hold.children.and_then(Value::as_object) {
                                resolve_follows_recursive(ch, entities, holds);
                            }
                        }
                    }
                    resolve_follows_recursive(raw_holds, &entities, &mut holds);
                }
                holds.sort_by(compare_holds);
                scenes.push(SceneDef {
                    name,
                    ground_rgb: sc_ground,
                    holds,
                    change: passage::change_of(raw_sc.change, changes),
                });
            }
        }

        // 3b. Multiplane backplates: each raw web `Backplate` whose `id` names a natively painted
        //     entity (instance) drives its layer motion (first match wins; others are web-only).
        if let Some(raw_backplates) = raw_book.backplates.and_then(Value::as_array) {
            for bp in raw_backplates {
                let Some(id) = bp.get("id").and_then(Value::as_str) else { continue };
                let Some(ent) = entities.iter_mut().find(|e| e.id == id) else { continue };
                if ent.layer_motion.is_none() && ent.forms.iter().any(|f| f.painting_idx.is_some()) {
                    ent.layer_motion = Some(LayerMotion::decode(bp));
                }
            }
        }

        // 3c. Previous-position slots: one per (instance, painting), so every instance keeps its
        //     own trail even when several share one definition and painting.
        let mut prev_slots: Vec<PrevPositionSlot> = Vec::new();
        for ent in &mut entities {
            let mut slot_by_painting: Vec<Option<usize>> = vec![None; paintings.len()];
            for form in &mut ent.forms {
                form.prev_slot_idx = form.painting_idx.map(|p_idx| {
                    *slot_by_painting[p_idx].get_or_insert_with(|| {
                        prev_slots.push(PrevPositionSlot {
                            positions: vec![[0.0; 2]; paintings[p_idx].count],
                            valid_len: 0,
                            flight: FlightTrack::new(paintings[p_idx].count),
                        });
                        prev_slots.len() - 1
                    })
                });
            }
        }

        // Pre-reserve exact worst-case instance buffer capacity so `step()` never reallocates.
        // A direct passage can draw two distinct paintings of one entity at once (a paired
        // crossfade), and paintings can be reused across entities: count each entity's two
        // largest distinct paintings too.
        let total_dots: usize = paintings.iter().map(|p| p.count).sum();
        let paired_dots: usize = entities
            .iter()
            .map(|ent| {
                let (mut top, mut second): (Option<usize>, Option<usize>) = (None, None);
                for p_idx in ent.forms.iter().filter_map(|f| f.painting_idx) {
                    if top == Some(p_idx) || second == Some(p_idx) {
                        continue;
                    }
                    let count = paintings[p_idx].count;
                    if top.map_or(true, |t| count > paintings[t].count) {
                        second = top;
                        top = Some(p_idx);
                    } else if second.map_or(true, |s| count > paintings[s].count) {
                        second = Some(p_idx);
                    }
                }
                top.map_or(0, |t| paintings[t].count) + second.map_or(0, |s| paintings[s].count)
            })
            .sum();
        let thread_dots: usize = entities
            .iter()
            .filter_map(|e| e.forms.iter().filter_map(|f| f.thread.as_ref().map(|t| t.dot_count)).max())
            .sum();
        let reserve_instances = (total_dots.max(paired_dots) + thread_dots).min(max_instances);
        let entity_count = entities.len();

        let authored_transparent = raw_book.transparent.and_then(Value::as_bool).unwrap_or(false);
        let authored_look_val = raw_book.look.or(raw_book.style);
        let authored_look_raw = authored_look_val
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default();
        let resolved_look = resolve_book_look(authored_look_val, authored_transparent);
        let mut paint_style_params = resolved_look.paint_style_params;
        let depth_params = resolved_look.depth_params;
        let mut glow = resolved_look.glow;
        let ground = resolved_look.ground_rgb.unwrap_or(ground);
        // Keep `paint_style_params` & `glow` finite and bounded.
        glow = glow.clamp(0.0, 3.0);
        for v in &mut paint_style_params {
            if !v.is_finite() {
                *v = 0.0;
            }
        }
        let authored_look = super::looks::BaseBookLook {
            ground_rgb: ground,
            paint_style_params,
            depth_params,
            glow,
            wide_by: resolved_look.wide_by,
            strength: resolved_look.strength,
            vary: resolved_look.vary,
        };
        let initial_params = pack_params_full(ground, depth_params, glow, &paint_style_params);
        let modes = scenes.iter().flat_map(|s| {
            let held = s.holds.iter().flat_map(|h| h.rules.iter().flatten().map(|r| r.mode));
            s.change.map(|r| r.mode).into_iter().chain(held)
        });
        let book_change = passage::change_of(raw_book.change, changes);
        // A book that authors any passage (a book or scene `change`, or a hold rule) starts on
        // its own styles for named navigation; an unauthored one keeps the legacy dt easing.
        let authored = book_change.is_some()
            || scenes
                .iter()
                .any(|s| s.change.is_some() || s.holds.iter().any(|h| h.rules.iter().any(Option::is_some)));
        let role_defaults: Vec<(String, [f32; 3])> = raw_book
            .role_defaults
            .and_then(Value::as_object)
            .or_else(|| raw_book.palette.and_then(Value::as_object))
            .map(|map| {
                map.iter()
                    .filter_map(|(k, v)| parse_color_value(v).map(|rgb| (k.clone(), rgb)))
                    .collect()
            })
            .unwrap_or_default();
        let passages = Passages::new(book_change, modes);
        Ok(Self {
            paintings,
            entities,
            palettes,
            scenes,
            default_ground: ground,
            max_instances,
            prev_slots,
            scratch_hold_a: vec![None; entity_count],
            scratch_hold_b: vec![None; entity_count],
            scratch_ordered: Vec::with_capacity(entity_count),
            scratch_eff_depth: vec![0.0; entity_count],
            scratch_eff_delta_depth: vec![0.0; entity_count],
            scratch_eff_delta_at: vec![[0.0; 2]; entity_count],
            scratch_eff_hidden: vec![false; entity_count],
            scratch_eff_alpha_mul: vec![1.0; entity_count],
            scratch_eff_scale_mul: vec![1.0; entity_count],
            scratch_demand: vec![0; entity_count],
            scratch_quota: vec![0; entity_count],
            scratch_live_pos: vec![[0.0; 3]; entity_count],
            scratch_thread_anchors: Vec::with_capacity(MAX_THREAD_FOLLOWS),
            authored_look,
            authored_look_raw,
            authored_transparent,
            paint_style_params,
            depth_params,
            glow,
            look_wide_by: resolved_look.wide_by,
            look_strength: resolved_look.strength,
            look_vary: resolved_look.vary,
            role_defaults,
            durable_role_overrides: std::collections::BTreeMap::new(),
            preview_role_overrides: std::collections::BTreeMap::new(),
            role_remaps: RoleRemapTable::default(),
            current_scene_pos: 0.0,
            target_scene_index: 0,
            last_scene_index: None,
            pointer_x: 0.5,
            pointer_y: 0.5,
            pointer_prev_x: 0.5,
            pointer_prev_y: 0.5,
            pointer_vx: 0.0,
            pointer_vy: 0.0,
            pointer_active: false,
            pointer_down: false,
            pointer_energy: 0.0,
            instance_bytes: Vec::with_capacity(reserve_instances * BRUSHWORK_INSTANCE_STRIDE_BYTES),
            instance_count: 0,
            params_f32: initial_params,
            active_scene_index: 0,
            entity_bounds: (0..entity_count)
                .map(|idx| BrushworkEntityBounds {
                    entity_index: idx as u32,
                    ..BrushworkEntityBounds::default()
                })
                .collect(),
            entity_ranges: Vec::with_capacity(entity_count),
            entity_overrides: vec![BrushworkEntityOverride::default(); entity_count],
            stroke_controls: StrokeControls::default(),
            transition: TransitionSettings::default(),
            wind: WindField::new(),
            choice: if authored { Choice::Authored } else { Choice::Unset },
            passages,
            nav: None,
            route: None,
            route_secs: passage::DEFAULT_SECONDS,
        })
    }

}

/// A painting's per-dot multiplier (`s` or `o`) at `i`: 1 when the array, its entry, or a finite
/// number there is missing; otherwise clamped to `[0, max]`.
pub(super) fn per_dot_multiplier(arr: Option<&Vec<Value>>, i: usize, max: f32) -> f32 {
    arr.and_then(|a| a.get(i))
        .and_then(Value::as_f64)
        .map(|v| v as f32)
        .filter(|v| v.is_finite())
        .map_or(1.0, |v| v.clamp(0.0, max))
}

/// Purely generic painter's order comparator:
/// 1. Farthest `depth` drawn first (`depth` descending)
/// 2. Explicit `order` ascending
/// 3. Larger `size` backdrop behind smaller foreground subject (`size` descending)
/// 4. Deterministic `entity_idx` ascending

pub(super) fn num_f32(val: Option<&Value>, fallback: f32) -> f32 {
    val.and_then(Value::as_f64).map(|v| v as f32).unwrap_or(fallback)
}

/// Decodes one `swing` of a form. Planar fields keep their legacy lenient defaults. A `part` that is
/// said must name one of the painting's parts (web `partOf` refuses any other): an unknown,
/// non-string or out-of-range part leaves the swing out instead of turning the whole entity. A swing
/// that says bones (`hinge`, `joints`, or a non-zero `set`) must say them validly
/// ([`BoneChain::decode`]) or is likewise left out.

pub(super) fn decode_hold_effects(val: Option<&Value>) -> ([[f32; 4]; MAX_HOLD_EFFECTS], usize) {
    let mut out = [[0.0_f32; 4]; MAX_HOLD_EFFECTS];
    let mut len = 0;
    let listed: &[Value] = match val {
        Some(Value::Array(list)) => list,
        Some(one @ Value::Object(_)) => std::slice::from_ref(one),
        _ => &[],
    };
    for raw in listed {
        if len == MAX_HOLD_EFFECTS {
            break;
        }
        let Some(fx) = raw.as_object() else { continue };
        if fx.get("returns") != Some(&Value::Bool(true)) {
            continue;
        }
        let Some(duration) = fx.get("duration").and_then(finite_f32).filter(|d| *d > 0.0) else { continue };
        let Some(mv) = fx.get("move").and_then(Value::as_array) else { continue };
        let (Some(mx), Some(my)) = (mv.first().and_then(finite_f32), mv.get(1).and_then(finite_f32)) else {
            continue;
        };
        let mz = match mv.get(2) {
            None | Some(Value::Null) => 0.0,
            Some(z) => match finite_f32(z) {
                Some(z) => z,
                None => continue,
            },
        };
        if mv.len() > 3 {
            continue;
        }
        out[len] = [mx, my, mz, duration];
        len += 1;
    }
    (out, len)
}

/// Whether a field is said at all (absent and JSON `null` are both unsaid).
pub(super) fn is_said(val: Option<&Value>) -> bool {
    !matches!(val, None | Some(Value::Null))
}

/// A finite JSON number as a finite `f32`.
pub(super) fn finite_f32(val: &Value) -> Option<f32> {
    let v = val.as_f64()? as f32;
    v.is_finite().then_some(v)
}

/// An optional finite number: unsaid gives `fallback`; said but not a finite number is `None`.
pub(super) fn said_f32(val: Option<&Value>, fallback: f32) -> Option<f32> {
    if is_said(val) {
        finite_f32(val?)
    } else {
        Some(fallback)
    }
}

/// Exactly two finite numbers (`[across, down]`).
pub(super) fn pair_f32(val: Option<&Value>) -> Option<[f32; 2]> {
    match val?.as_array()?.as_slice() {
        [a, b] => Some([finite_f32(a)?, finite_f32(b)?]),
        _ => None,
    }
}

/// A Paperclip-resolved `["#rrggbb", ...]` (or `#rgb`) palette as painted bytes;
/// an entry that is not a `#rgb`/`#rrggbb` string is `None` and keeps the painted colour.
pub(super) fn hex_palette(val: Option<&Value>) -> Vec<Option<[u8; 3]>> {
    let Some(arr) = val.and_then(Value::as_array) else { return Vec::new() };
    arr.iter()
        .map(|v| {
            let hex = v.as_str()?.trim();
            let clean = hex.strip_prefix('#')?;
            let ok = (clean.len() == 3 || clean.len() == 6)
                && clean.bytes().all(|b| b.is_ascii_hexdigit());
            ok.then(|| parse_hex_color(hex).map(|c| (c * 255.0).round().clamp(0.0, 255.0) as u8))
        })
        .collect()
}

/// Merges a hold palette over its entity's, index by index, into a shared table. `None` when
/// neither recolours anything, so an untouched hold's bytes stay exactly the painting's.
fn resolve_palette(palettes: &mut Vec<Vec<Option<[u8; 3]>>>, layers: &[&[Option<[u8; 3]>]]) -> Option<usize> {
    let len = layers.iter().map(|l| l.len()).max().unwrap_or(0);
    let table: Vec<Option<[u8; 3]>> = (0..len)
        .map(|k| layers.iter().find_map(|l| l.get(k).copied().flatten()))
        .collect();
    if table.iter().all(Option::is_none) {
        return None;
    }
    Some(palettes.iter().position(|t| *t == table).unwrap_or_else(|| {
        palettes.push(table);
        palettes.len() - 1
    }))
}

/// A hold's static `turn` (one `{ axis, angle }` or a list, the first said first) as web
/// `standing.js` `setOf` builds it: each `turnAbout(axis, angle)` composed after the table so far.
/// `axis` is `"across"`, `"upright"`, `"depth"` or three numbers (normalised); an entry without a
/// finite angle or a usable axis is left out. `None` when nothing is turned, so an unturned book
/// keeps its exact bytes.
pub(super) fn decode_hold_turn(val: Option<&Value>) -> Option<[f32; 9]> {
    let list: &[Value] = match val? {
        Value::Array(arr) => arr,
        one @ Value::Object(_) => std::slice::from_ref(one),
        _ => return None,
    };
    let mut table: Option<[f64; 9]> = None;
    for one in list {
        let Some(angle) = one.get("angle").and_then(Value::as_f64).filter(|a| a.is_finite()) else { continue };
        let axis: [f64; 3] = match one.get("axis") {
            Some(Value::String(name)) => match name.as_str() {
                "across" => [1.0, 0.0, 0.0],
                "upright" => [0.0, 1.0, 0.0],
                "depth" => [0.0, 0.0, 1.0],
                _ => continue,
            },
            Some(Value::Array(arr)) if arr.len() == 3 => {
                let mut v = [0.0; 3];
                for (k, n) in arr.iter().enumerate() {
                    v[k] = n.as_f64().unwrap_or(f64::NAN);
                }
                v
            }
            _ => continue,
        };
        let long = axis[0].hypot(axis[1]).hypot(axis[2]);
        if !(long.is_finite() && long > 0.0) {
            continue;
        }
        let [x, y, z] = axis.map(|v| v / long);
        let (s, c) = angle.sin_cos();
        let t = 1.0 - c;
        let turn = [
            t * x * x + c, t * x * y - s * z, t * x * z + s * y,
            t * x * y + s * z, t * y * y + c, t * y * z - s * x,
            t * x * z - s * y, t * y * z + s * x, t * z * z + c,
        ];
        table = Some(match table {
            None => turn,
            // web `after(turn, table)`: row-major `turn × table`.
            Some(b) => std::array::from_fn(|n| {
                let (r, col) = (n / 3 * 3, n % 3);
                turn[r] * b[col] + turn[r + 1] * b[col + 3] + turn[r + 2] * b[col + 6]
            }),
        });
    }
    table.map(|t| t.map(|v| v as f32))
}

pub(super) fn parse_hex_color(hex: &str) -> [f32; 3] {
    let trimmed = hex.trim();
    let clean = trimmed.strip_prefix('#').unwrap_or(trimmed);
    if clean.len() == 3 {
        if let Ok(val) = u16::from_str_radix(clean, 16) {
            let r = ((val >> 8) & 0xF) as f32 * 17.0 / 255.0;
            let g = ((val >> 4) & 0xF) as f32 * 17.0 / 255.0;
            let b = (val & 0xF) as f32 * 17.0 / 255.0;
            return [r, g, b];
        }
    } else if clean.len() == 6 {
        if let Ok(val) = u32::from_str_radix(clean, 16) {
            return [
                ((val >> 16) & 0xFF) as f32 / 255.0,
                ((val >> 8) & 0xFF) as f32 / 255.0,
                (val & 0xFF) as f32 / 255.0,
            ];
        }
    }
    [0.08, 0.10, 0.16]
}

/// Returns visible book-level `Backplate` IDs that are NOT backed by a painted hold in every
/// scene (Rust equivalent of Web `portablePlaneCoverage` in `brushworkPlayback.ts`).
///
/// The native GPU Brushwork renderer only draws painted particle holds (not raw backplate images).
/// If this returns a non-empty list, the book requires `brushwork-js` rather than `brushwork-gpu`
/// so native players show a poster + honest capability diagnostic instead of silently dropping planes.
pub fn uncovered_image_backplates<'a>(
    book: &Value,
    resolve_asset: impl Fn(&str) -> Option<&'a [u8]>,
) -> Vec<String> {
    fn has_real_painting<'a>(
        paintings: Option<&Map<String, Value>>,
        painting: Option<&str>,
        resolve_asset: &impl Fn(&str) -> Option<&'a [u8]>,
    ) -> bool {
        let Some(name) = painting.filter(|s| !s.is_empty()) else {
            return false;
        };
        let Some(entry) = paintings.and_then(|m| m.get(name)) else {
            return false;
        };
        if let Some(asset_key) = crate::dwpt::dwpt_ref_asset(entry) {
            return resolve_asset(asset_key).is_some();
        }
        entry.is_object()
    }

    fn hold_is_painted<'a>(
        paintings: Option<&Map<String, Value>>,
        entities: Option<&Map<String, Value>>,
        key: &str,
        raw_hold: &RawHold<'_>,
        bound_painting: Option<&str>,
        resolve_asset: &impl Fn(&str) -> Option<&'a [u8]>,
    ) -> bool {
        let entity_key = raw_hold.of.and_then(Value::as_str).unwrap_or(key);
        let Some(forms) = entities
            .and_then(|e| e.get(entity_key))
            .and_then(Value::as_object)
            .and_then(|e| RawEntity::from_map(e).forms)
            .and_then(Value::as_object)
        else {
            return false;
        };
        if forms.is_empty() {
            return false;
        }
        let target_as = raw_hold.as_form.and_then(Value::as_str).unwrap_or("main");
        let chosen = forms.get(target_as).or_else(|| forms.get("main"));
        let check_form = |f: &Value| {
            let p = f
                .as_object()
                .and_then(|o| RawForm::from_map(o).painting)
                .and_then(Value::as_str);
            (bound_painting.is_none() || p == bound_painting)
                && has_real_painting(paintings, p, resolve_asset)
        };
        if let Some(f) = chosen {
            check_form(f)
        } else {
            forms.values().all(check_form)
        }
    }

    fn scene_covers_plate<'a>(
        paintings: Option<&Map<String, Value>>,
        entities: Option<&Map<String, Value>>,
        holds: &Map<String, Value>,
        plate_id: &str,
        bound_painting: Option<&str>,
        resolve_asset: &impl Fn(&str) -> Option<&'a [u8]>,
    ) -> bool {
        for (k, v) in holds {
            let Some(h) = v.as_object() else { continue };
            let raw_hold = RawHold::from_map(h);
            let is_hidden = raw_hold.visible.and_then(Value::as_bool) == Some(false)
                || raw_hold.alpha.and_then(Value::as_f64).is_some_and(|a| a <= 0.0);
            if k == plate_id
                && !is_hidden
                && hold_is_painted(paintings, entities, k, &raw_hold, bound_painting, resolve_asset)
            {
                return true;
            }
            if !is_hidden {
                if let Some(children) = raw_hold.children.and_then(Value::as_object) {
                    if scene_covers_plate(
                        paintings,
                        entities,
                        children,
                        plate_id,
                        bound_painting,
                        resolve_asset,
                    ) {
                        return true;
                    }
                }
            }
        }
        false
    }

    let Some(book_obj) = book.as_object() else {
        return Vec::new();
    };
    let raw_book = RawBook::from_map(book_obj);
    let Some(plates) = raw_book.backplates.and_then(Value::as_array) else {
        return Vec::new();
    };
    let paintings = raw_book.paintings.and_then(Value::as_object);
    let entities = raw_book.entities.and_then(Value::as_object);
    let scenes: Vec<RawScene<'_>> = raw_book
        .scenes
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_object)
                .map(RawScene::from_map)
                .collect()
        })
        .unwrap_or_default();

    let mut uncovered = Vec::new();
    for plate in plates {
        let Some(p) = plate.as_object() else { continue };
        let Some(id) = p.get("id").and_then(Value::as_str).filter(|s| !s.is_empty()) else {
            continue;
        };
        if p.get("visible").and_then(Value::as_bool) == Some(false) {
            continue;
        }
        if p.get("opacity").and_then(Value::as_f64).is_some_and(|op| op <= 0.0) {
            continue;
        }
        let bound = p.get("painting").and_then(Value::as_str).filter(|s| !s.is_empty());
        let covered = !scenes.is_empty()
            && scenes.iter().all(|raw_sc| {
                raw_sc
                    .holds
                    .and_then(Value::as_object)
                    .is_some_and(|holds| {
                        scene_covers_plate(paintings, entities, holds, id, bound, &resolve_asset)
                    })
            });
        if !covered && !uncovered.iter().any(|existing| existing == id) {
            uncovered.push(id.to_string());
        }
    }
    uncovered
}
