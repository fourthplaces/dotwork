//! Pure, zero-I/O, zero-GPU single-source Brushwork choreography & brushstroke instance engine.
//!
//! Written **once** in safe Rust and shared across:
//! - Apple (iOS / iPadOS / macOS Metal) via `dotwork-player-ffi` C ABI
//! - Android (Compose / GLES3 / Vulkan) via `dotwork-player-ffi` JNI / C ABI
//! - Web (WebGPU / WebGL2) via `dotwork-wasm` (`WasmBrushworkEngine`)
//!
//! Emits tight 32-byte per-brushstroke instances (`BRUSHWORK_INSTANCE_STRIDE_BYTES`) and
//! 32-byte `BrushworkParams` uniforms matching the single-source WGSL shaders
//! (`brushwork_strokes.wgsl` + `brushwork_present.wgsl`) compiled by `dotwork-compiler` via Naga.
//!
//! All entity, form, painting, and previous-position buffers are indexed by `usize` and pre-sized
//! at load time so [`BrushworkEngine::step`] performs **zero heap allocations per frame** on the
//! 60/120fps hot path (verified by `tests/brushwork_alloc.rs`).

use std::f32::consts::PI;

use serde_json::Value;

/// Fixed 32-byte per-instance stride matching `brushwork_strokes.wgsl`:
/// `p0: vec2<f32>` (0..8), `p1: vec2<f32>` (8..16), `size_depth: vec2<f32>` (16..24),
/// `color: unorm8x4` (24..28), `brush: unorm8x4` (28..32).
pub const BRUSHWORK_INSTANCE_STRIDE_BYTES: usize = 32;

/// Number of `f32` values in `BrushworkParams` uniform block (32 bytes):
/// `[ground_r, ground_g, ground_b, darker, smaller, dark_from, dark_over, glow]`.
pub const BRUSHWORK_PARAMS_F32_COUNT: usize = 8;

#[derive(Debug, Clone)]
struct SwingMotion {
    part_index: i32, // -1 means whole entity
    about_x: f32,
    about_y: f32,
    angle: f32,
    duration: f32,
    phase: f32,
    lag: f32,
}

#[derive(Debug, Clone)]
struct RunMotion {
    by_x: f32,
    by_y: f32,
    speed: f32,
    round: bool,
}

#[derive(Debug, Clone)]
struct SwirlMotion {
    at_x: f32,
    at_y: f32,
    size: f32,
    speed: f32,
}

#[derive(Debug, Clone)]
struct PaintedCloud {
    aspect: f32,
    count: usize,
    ux: Vec<f32>,
    uy: Vec<f32>,
    r: Vec<u8>,
    g: Vec<u8>,
    b: Vec<u8>,
    a: Vec<u8>,
    part: Vec<i16>,
    angle_byte: Vec<u8>,
    elong_byte: Vec<u8>,
    size_scale: Vec<f32>,
    seed_byte: Vec<u8>,
}

#[derive(Debug, Clone)]
struct EntityForm {
    painting_idx: Option<usize>,
    prev_slot_idx: Option<usize>,
    swings: Vec<SwingMotion>,
    runs: Option<RunMotion>,
    swirls: Vec<SwirlMotion>,
    has_wave_path: bool,
    wave_speed: f32,
}

#[derive(Debug, Clone)]
struct EntityDef {
    id: String,
    brush_scale: f32,
    forms: Vec<EntityForm>,
}

/// Same-frame evaluated viewport-pixel bounding box for one Brushwork entity.
/// Layout is `#[repr(C)]` for zero-copy FFI transfer into Apple Metal / SwiftUI overlays.
#[repr(C)]
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct BrushworkEntityBounds {
    pub entity_index: u32,
    pub visible: u32,
    pub min_x: f32,
    pub min_y: f32,
    pub max_x: f32,
    pub max_y: f32,
    pub depth: f32,
    pub presence: f32,
}

/// Reversible temporary per-entity parameter override for live 120Hz authoring preview/cancel.
#[derive(Debug, Clone, Copy, PartialEq)]
struct BrushworkEntityOverride {
    active: bool,
    scale_mul: f32,
    alpha_mul: f32,
    offset_x: f32,
    offset_y: f32,
}

impl Default for BrushworkEntityOverride {
    fn default() -> Self {
        Self {
            active: false,
            scale_mul: 1.0,
            alpha_mul: 1.0,
            offset_x: 0.0,
            offset_y: 0.0,
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct SceneHold {
    entity_idx: usize,
    form_idx: usize,
    order: i32,
    at_x: f32,
    at_y: f32,
    size: f32,
    depth: f32,
    alpha: f32,
}

#[derive(Debug, Clone)]
struct SceneDef {
    name: String,
    ground_rgb: [f32; 3],
    holds: Vec<SceneHold>,
}

#[derive(Debug, Clone)]
struct PrevPositionSlot {
    positions: Vec<[f32; 2]>,
    valid_len: usize,
}

/// Summary metadata from the most recent [`BrushworkEngine::step`] evaluation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BrushworkStepSummary {
    pub instance_count: usize,
    pub scene_index: usize,
}

/// Pure-Rust single-source Brushwork choreography & brushstroke instance generator.
#[derive(Debug)]
pub struct BrushworkEngine {
    paintings: Vec<PaintedCloud>,
    entities: Vec<EntityDef>,
    scenes: Vec<SceneDef>,
    default_ground: [f32; 3],
    max_instances: usize,

    // Pre-allocated per-(entity, painting) previous-position slots (zero per-frame HashMap/String churn).
    prev_slots: Vec<PrevPositionSlot>,

    // Reusable per-frame scratch tables (zero heap allocations during `step`).
    scratch_hold_a: Vec<Option<usize>>,
    scratch_hold_b: Vec<Option<usize>>,
    scratch_ordered: Vec<usize>,

    current_scene_pos: f32,
    target_scene_index: usize,
    last_scene_index: Option<usize>,

    // Interactive pointer / touch wind-wake state (normalized viewport [0..1]).
    pointer_x: f32,
    pointer_y: f32,
    pointer_prev_x: f32,
    pointer_prev_y: f32,
    pointer_vx: f32,
    pointer_vy: f32,
    pointer_active: bool,
    pointer_down: bool,
    pointer_energy: f32,

    // Pre-reserved output buffers (zero per-frame heap churn).
    instance_bytes: Vec<u8>,
    instance_count: usize,
    params_f32: [f32; BRUSHWORK_PARAMS_F32_COUNT],
    active_scene_index: usize,
    entity_bounds: Vec<BrushworkEntityBounds>,
    entity_overrides: Vec<BrushworkEntityOverride>,
}

impl BrushworkEngine {
    /// Decodes a Brushwork `book.json` (`skin.book`) byte slice into an executable engine.
    pub fn from_book_json_bytes(book_bytes: &[u8], max_instances: usize) -> Result<Self, String> {
        let text = std::str::from_utf8(book_bytes)
            .map_err(|e| format!("Invalid Brushwork book UTF-8: {e}"))?;
        let root: Value = serde_json::from_str(text)
            .map_err(|e| format!("Invalid Brushwork book JSON: {e}"))?;
        Self::from_book_value(&root, max_instances)
    }

    /// Decodes a parsed Brushwork `book` JSON [`Value`].
    pub fn from_book_value(root: &Value, max_instances: usize) -> Result<Self, String> {
        let Some(obj) = root.as_object() else {
            return Err("Brushwork book JSON must be an object.".to_string());
        };
        let max_instances = max_instances.max(1024);

        let mut ground = [0.055_f32, 0.071, 0.110];
        if let Some(hex) = obj
            .get("palette")
            .and_then(Value::as_object)
            .and_then(|p| p.get("ground"))
            .and_then(Value::as_str)
            .or_else(|| obj.get("ground").and_then(Value::as_str))
        {
            ground = parse_hex_color(hex);
        }

        // 1. Decode paintings into compact SoA vectors indexed by `usize`.
        let mut paintings: Vec<PaintedCloud> = Vec::new();
        let mut painting_names: Vec<&str> = Vec::new();
        let mut painting_parts: Vec<Vec<&str>> = Vec::new();

        if let Some(raw_paintings) = obj.get("paintings").and_then(Value::as_object) {
            for (key, val) in raw_paintings {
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

                let parts_list: Vec<&str> = p_obj
                    .get("parts")
                    .and_then(Value::as_array)
                    .map(|arr| arr.iter().filter_map(Value::as_str).collect())
                    .unwrap_or_default();

                let cs = p_obj.get("c").and_then(Value::as_array);
                let ps = p_obj.get("p").and_then(Value::as_array);
                let angles = p_obj.get("a").and_then(Value::as_array);
                let ws = p_obj.get("w").and_then(Value::as_array);
                let rls = p_obj.get("rl").and_then(Value::as_array);

                let n = xs.len();
                let mut ux = Vec::with_capacity(n);
                let mut uy = Vec::with_capacity(n);
                let mut r_arr = Vec::with_capacity(n);
                let mut g_arr = Vec::with_capacity(n);
                let mut b_arr = Vec::with_capacity(n);
                let mut a_arr = Vec::with_capacity(n);
                let mut part_arr = Vec::with_capacity(n);
                let mut angle_arr = Vec::with_capacity(n);
                let mut elong_arr = Vec::with_capacity(n);
                let mut size_arr = Vec::with_capacity(n);
                let mut seed_arr = Vec::with_capacity(n);

                for i in 0..n {
                    let x_px = xs[i].as_f64().unwrap_or(0.0) as f32;
                    let y_px = ys[i].as_f64().unwrap_or(0.0) as f32;
                    ux.push(x_px / width - 0.5);
                    uy.push((y_px / height - 0.5) * aspect);

                    let ci = cs
                        .and_then(|arr| arr.get(i))
                        .and_then(Value::as_i64)
                        .unwrap_or(0)
                        .clamp(0, (pal_rgb.len() - 1) as i64) as usize;
                    let rgb = pal_rgb[ci];
                    r_arr.push((rgb[0] * 255.0).round().clamp(0.0, 255.0) as u8);
                    g_arr.push((rgb[1] * 255.0).round().clamp(0.0, 255.0) as u8);
                    b_arr.push((rgb[2] * 255.0).round().clamp(0.0, 255.0) as u8);
                    a_arr.push(232);

                    let p_idx = ps
                        .and_then(|arr| arr.get(i))
                        .and_then(Value::as_i64)
                        .unwrap_or(0) as i16;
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
                    size_arr.push(sz);

                    let h = (i as u32).wrapping_mul(2_654_435_761);
                    seed_arr.push(((h >> 24) & 0xFF) as u8);
                }

                painting_names.push(key.as_str());
                painting_parts.push(parts_list);
                paintings.push(PaintedCloud {
                    aspect,
                    count: n,
                    ux,
                    uy,
                    r: r_arr,
                    g: g_arr,
                    b: b_arr,
                    a: a_arr,
                    part: part_arr,
                    angle_byte: angle_arr,
                    elong_byte: elong_arr,
                    size_scale: size_arr,
                    seed_byte: seed_arr,
                });
            }
        }

        // 2. Decode entities and forms into dense `usize`-indexed arrays, pre-allocating previous-position slots.
        let mut entities: Vec<EntityDef> = Vec::new();
        let mut entity_names: Vec<&str> = Vec::new();
        let mut entity_form_maps: Vec<(Vec<&str>, usize)> = Vec::new();
        let mut prev_slots: Vec<PrevPositionSlot> = Vec::new();

        if let Some(raw_entities) = obj.get("entities").and_then(Value::as_object) {
            for (eid, val) in raw_entities {
                let Some(e_obj) = val.as_object() else { continue };
                let brush = num_f32(e_obj.get("brush"), 0.5);
                let mut forms: Vec<EntityForm> = Vec::new();
                let mut form_names: Vec<&str> = Vec::new();
                let mut default_form_idx = 0usize;
                let mut prev_slot_by_painting: Vec<Option<usize>> = vec![None; paintings.len()];

                if let Some(raw_forms) = e_obj.get("forms").and_then(Value::as_object) {
                    for (fname, fval) in raw_forms {
                        let Some(f_obj) = fval.as_object() else { continue };
                        let painting_key = f_obj
                            .get("painting")
                            .and_then(Value::as_str)
                            .unwrap_or("");
                        let painting_idx = painting_names.iter().position(|&k| k == painting_key);
                        let prev_slot_idx = painting_idx.map(|p_idx| {
                            if let Some(slot_idx) = prev_slot_by_painting[p_idx] {
                                slot_idx
                            } else {
                                let slot_idx = prev_slots.len();
                                let cap = paintings[p_idx].count;
                                prev_slots.push(PrevPositionSlot {
                                    positions: vec![[0.0; 2]; cap],
                                    valid_len: 0,
                                });
                                prev_slot_by_painting[p_idx] = Some(slot_idx);
                                slot_idx
                            }
                        });
                        let p_parts = painting_idx.map(|p_idx| &painting_parts[p_idx]);

                        let mut swings = Vec::new();
                        if let Some(raw_swings) = f_obj.get("swing").and_then(Value::as_array) {
                            for sw in raw_swings {
                                let Some(sw_obj) = sw.as_object() else { continue };
                                let about = sw_obj.get("about").and_then(Value::as_array);
                                let part_idx = sw_obj
                                    .get("part")
                                    .and_then(Value::as_str)
                                    .and_then(|name| {
                                        p_parts.and_then(|list| list.iter().position(|&p| p == name))
                                    })
                                    .map(|idx| idx as i32)
                                    .unwrap_or(-1);
                                swings.push(SwingMotion {
                                    part_index: part_idx,
                                    about_x: about.and_then(|a| a.first()).and_then(Value::as_f64).unwrap_or(0.0) as f32,
                                    about_y: about.and_then(|a| a.get(1)).and_then(Value::as_f64).unwrap_or(0.0) as f32,
                                    angle: num_f32(sw_obj.get("angle"), 0.05),
                                    duration: num_f32(sw_obj.get("duration"), 2.5).max(0.2),
                                    phase: num_f32(sw_obj.get("phase"), 0.0),
                                    lag: num_f32(sw_obj.get("lag"), 0.0),
                                });
                            }
                        }

                        let runs = f_obj.get("runs").and_then(Value::as_object).map(|r_obj| {
                            let by = r_obj.get("by").and_then(Value::as_array);
                            RunMotion {
                                by_x: by.and_then(|a| a.first()).and_then(Value::as_f64).unwrap_or(-1.0) as f32,
                                by_y: by.and_then(|a| a.get(1)).and_then(Value::as_f64).unwrap_or(0.0) as f32,
                                speed: num_f32(r_obj.get("speed"), 0.01),
                                round: r_obj.get("round").and_then(Value::as_bool).unwrap_or(true),
                            }
                        });

                        let mut swirls = Vec::new();
                        let mut has_wave_path = false;
                        let mut wave_speed = 0.25_f32;
                        if let Some(raw_arrows) = f_obj.get("arrows").and_then(Value::as_array) {
                            for ar in raw_arrows {
                                let Some(ar_obj) = ar.as_object() else { continue };
                                let speed = num_f32(ar_obj.get("speed"), 0.02);
                                if let Some(sw_obj) = ar_obj.get("swirl").and_then(Value::as_object) {
                                    let at = sw_obj.get("at").and_then(Value::as_array);
                                    swirls.push(SwirlMotion {
                                        at_x: at.and_then(|a| a.first()).and_then(Value::as_f64).unwrap_or(0.0) as f32,
                                        at_y: at.and_then(|a| a.get(1)).and_then(Value::as_f64).unwrap_or(0.0) as f32,
                                        size: num_f32(sw_obj.get("size"), 0.16),
                                        speed,
                                    });
                                } else if ar_obj.get("path").is_some() {
                                    has_wave_path = true;
                                    wave_speed = (speed.abs() * 14.0).max(0.05);
                                }
                            }
                        }

                        let f_idx = forms.len();
                        if f_idx == 0 || fname == "main" {
                            default_form_idx = f_idx;
                        }
                        form_names.push(fname.as_str());
                        forms.push(EntityForm {
                            painting_idx,
                            prev_slot_idx,
                            swings,
                            runs,
                            swirls,
                            has_wave_path,
                            wave_speed,
                        });
                    }
                }

                entity_names.push(eid.as_str());
                entity_form_maps.push((form_names, default_form_idx));
                entities.push(EntityDef {
                    id: eid.clone(),
                    brush_scale: brush,
                    forms,
                });
            }
        }

        // 3. Decode scenes using purely generic painter's order:
        //    depth descending (farthest first) -> explicit `order` ascending -> size descending (broader backdrop behind smaller subject) -> entity_idx.
        let mut scenes = Vec::new();
        if let Some(raw_scenes) = obj.get("scenes").and_then(Value::as_array) {
            for (idx, sc) in raw_scenes.iter().enumerate() {
                let Some(sc_obj) = sc.as_object() else { continue };
                let name = sc_obj
                    .get("name")
                    .and_then(Value::as_str)
                    .map(str::to_string)
                    .unwrap_or_else(|| format!("scene-{idx}"));
                let sc_ground = sc_obj
                    .get("ground")
                    .and_then(Value::as_str)
                    .map(parse_hex_color)
                    .unwrap_or(ground);
                let mut holds = Vec::new();
                if let Some(raw_holds) = sc_obj.get("holds").and_then(Value::as_object) {
                    for (eid, hval) in raw_holds {
                        let Some(entity_idx) = entity_names.iter().position(|&k| k == eid.as_str()) else { continue };
                        if entities[entity_idx].forms.is_empty() {
                            continue;
                        }
                        let Some(h_obj) = hval.as_object() else { continue };
                        let at = h_obj.get("at").and_then(Value::as_array);
                        let (ref form_names, default_form_idx) = entity_form_maps[entity_idx];
                        let form_name = h_obj.get("as").and_then(Value::as_str).unwrap_or("main");
                        let form_idx = form_names.iter().position(|&k| k == form_name).unwrap_or(default_form_idx);
                        let order = h_obj
                            .get("order")
                            .and_then(Value::as_i64)
                            .unwrap_or(0) as i32;
                        holds.push(SceneHold {
                            entity_idx,
                            form_idx,
                            order,
                            at_x: at.and_then(|a| a.first()).and_then(Value::as_f64).unwrap_or(0.0) as f32,
                            at_y: at.and_then(|a| a.get(1)).and_then(Value::as_f64).unwrap_or(0.0) as f32,
                            size: num_f32(h_obj.get("size"), 1.0),
                            depth: num_f32(h_obj.get("depth"), 0.0),
                            alpha: num_f32(h_obj.get("alpha"), 1.0),
                        });
                    }
                }
                holds.sort_by(compare_holds);
                scenes.push(SceneDef {
                    name,
                    ground_rgb: sc_ground,
                    holds,
                });
            }
        }

        // Pre-reserve exact worst-case instance buffer capacity so `step()` never reallocates.
        let total_dots: usize = paintings.iter().map(|p| p.count).sum();
        let reserve_instances = total_dots.min(max_instances);
        let entity_count = entities.len();

        let initial_params = pack_params(ground);
        Ok(Self {
            paintings,
            entities,
            scenes,
            default_ground: ground,
            max_instances,
            prev_slots,
            scratch_hold_a: vec![None; entity_count],
            scratch_hold_b: vec![None; entity_count],
            scratch_ordered: Vec::with_capacity(entity_count),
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
            entity_overrides: vec![BrushworkEntityOverride::default(); entity_count],
        })
    }

    /// Stable entity IDs declared by the loaded Brushwork book, indexed by `entity_index`.
    pub fn entity_ids(&self) -> Vec<&str> {
        self.entities.iter().map(|e| e.id.as_str()).collect()
    }

    /// Same-frame evaluated viewport-pixel bounds for every entity from the latest [`Self::step`].
    pub fn entity_bounds(&self) -> &[BrushworkEntityBounds] {
        &self.entity_bounds
    }

    /// Applies a reversible temporary override to `entity_index` without mutating authored scenes.
    pub fn set_entity_override(
        &mut self,
        entity_index: usize,
        scale_mul: f32,
        alpha_mul: f32,
        offset_x: f32,
        offset_y: f32,
    ) -> bool {
        let Some(slot) = self.entity_overrides.get_mut(entity_index) else {
            return false;
        };
        slot.active = true;
        slot.scale_mul = if scale_mul.is_finite() {
            scale_mul.clamp(0.05, 8.0)
        } else {
            1.0
        };
        slot.alpha_mul = if alpha_mul.is_finite() {
            alpha_mul.clamp(0.0, 2.0)
        } else {
            1.0
        };
        slot.offset_x = if offset_x.is_finite() { offset_x } else { 0.0 };
        slot.offset_y = if offset_y.is_finite() { offset_y } else { 0.0 };
        true
    }

    /// Clears a temporary override for `entity_index`, restoring authored scene values immediately.
    pub fn clear_entity_override(&mut self, entity_index: usize) -> bool {
        let Some(slot) = self.entity_overrides.get_mut(entity_index) else {
            return false;
        };
        *slot = BrushworkEntityOverride::default();
        true
    }

    /// Clears all active temporary entity overrides.
    pub fn clear_all_entity_overrides(&mut self) {
        for slot in &mut self.entity_overrides {
            *slot = BrushworkEntityOverride::default();
        }
    }

    /// Scene names declared by the loaded Brushwork book, in order.
    pub fn scene_names(&self) -> Vec<&str> {
        self.scenes.iter().map(|s| s.name.as_str()).collect()
    }

    /// Total painted brushstrokes across all loaded paintings.
    pub fn total_painting_dots(&self) -> usize {
        self.paintings.iter().map(|p| p.count).sum()
    }

    /// Latest 32-byte-per-instance brushstroke vertex buffer generated by [`Self::step`].
    pub fn instance_bytes(&self) -> &[u8] {
        &self.instance_bytes
    }

    /// Latest instance count generated by [`Self::step`].
    pub fn instance_count(&self) -> usize {
        self.instance_count
    }

    /// Latest `BrushworkParams` uniform block (`8 x f32` = 32 bytes).
    pub fn params_f32(&self) -> &[f32; BRUSHWORK_PARAMS_F32_COUNT] {
        &self.params_f32
    }

    /// Active scene index after the latest [`Self::step`].
    pub fn active_scene_index(&self) -> usize {
        self.active_scene_index
    }

    /// Active scene name after the latest [`Self::step`].
    pub fn active_scene_name(&self) -> &str {
        self.scenes
            .get(self.active_scene_index)
            .map(|s| s.name.as_str())
            .unwrap_or("")
    }

    /// Updates interactive pointer / touch wind-wake coordinates in normalized `[0..1]` viewport space.
    ///
    /// - `active = true`: cursor is hovering or touch is on the canvas (parts strokes gently)
    /// - `down = true`: primary button pressed or touch dragging (stronger wake & directional gust)
    /// - `active = false`: pointer exited or touch lifted (wake decays smoothly back to rest)
    pub fn set_pointer(&mut self, x: f64, y: f64, active: bool, down: bool) {
        if x.is_finite() && y.is_finite() {
            let nx = (x as f32).clamp(0.0, 1.0);
            let ny = (y as f32).clamp(0.0, 1.0);
            if !self.pointer_active && active {
                self.pointer_prev_x = nx;
                self.pointer_prev_y = ny;
                self.pointer_vx = 0.0;
                self.pointer_vy = 0.0;
            }
            self.pointer_x = nx;
            self.pointer_y = ny;
        }
        self.pointer_active = active;
        self.pointer_down = active && down;
    }

    /// Evaluates one frame into the reusable internal 32-byte brushstroke buffer & params block.
    ///
    /// Strictly zero heap allocations per call.
    pub fn step(
        &mut self,
        time: f64,
        dt: f64,
        width: f64,
        height: f64,
        scene_id: Option<&str>,
        storyboard: Option<f64>,
        calm: bool,
    ) -> BrushworkStepSummary {
        let w = (width as f32).max(1.0);
        let h = (height as f32).max(1.0);
        let dt_f = (dt as f32).clamp(0.001, 0.05);
        let t = (if calm { time * 0.25 } else { time }) as f32;

        // Update spring-smoothed pointer wind-wake velocity & energy.
        if self.pointer_active {
            let inst_vx = ((self.pointer_x - self.pointer_prev_x) / dt_f).clamp(-4.0, 4.0);
            let inst_vy = ((self.pointer_y - self.pointer_prev_y) / dt_f).clamp(-4.0, 4.0);
            let vel_lerp = (dt_f * 14.0).min(1.0);
            self.pointer_vx = mix(self.pointer_vx, inst_vx, vel_lerp);
            self.pointer_vy = mix(self.pointer_vy, inst_vy, vel_lerp);
            let speed = self.pointer_vx.hypot(self.pointer_vy);
            let target_energy = if self.pointer_down {
                1.45
            } else {
                (0.65 + speed * 0.45).min(1.15)
            };
            let rate = if target_energy > self.pointer_energy {
                (dt_f * 11.0).min(1.0)
            } else {
                (dt_f * 4.5).min(1.0)
            };
            self.pointer_energy = mix(self.pointer_energy, target_energy, rate);
        } else {
            let decay = (1.0 - dt_f * 5.0).max(0.0);
            self.pointer_vx *= decay;
            self.pointer_vy *= decay;
            self.pointer_energy *= (1.0 - dt_f * 3.0).max(0.0);
            if self.pointer_energy < 0.002 {
                self.pointer_energy = 0.0;
            }
        }
        self.pointer_prev_x = self.pointer_x;
        self.pointer_prev_y = self.pointer_y;

        self.instance_bytes.clear();
        self.instance_count = 0;
        for (idx, b) in self.entity_bounds.iter_mut().enumerate() {
            *b = BrushworkEntityBounds {
                entity_index: idx as u32,
                visible: 0,
                min_x: 0.0,
                min_y: 0.0,
                max_x: 0.0,
                max_y: 0.0,
                depth: 0.0,
                presence: 0.0,
            };
        }

        if self.scenes.is_empty() {
            self.params_f32 = pack_params(self.default_ground);
            self.active_scene_index = 0;
            return BrushworkStepSummary {
                instance_count: 0,
                scene_index: 0,
            };
        }

        // Resolve continuous scene position from `storyboard` [0..1] OR discrete `scene_id` (zero alloc).
        let scene_float = if let Some(sb) = storyboard {
            if self.scenes.len() > 1 {
                let clamped = (sb as f32).clamp(0.0, 1.0);
                let pos = clamped * (self.scenes.len() - 1) as f32;
                self.current_scene_pos = pos;
                pos
            } else {
                self.current_scene_pos = 0.0;
                0.0
            }
        } else {
            if let Some(sid) = scene_id {
                if let Some(idx) = self.scenes.iter().position(|s| s.name == sid) {
                    if self.last_scene_index != Some(idx) {
                        self.last_scene_index = Some(idx);
                        self.target_scene_index = idx;
                    }
                }
            }
            let delta = self.target_scene_index as f32 - self.current_scene_pos;
            let rate = ((dt as f32).max(0.001) * 3.5).min(1.0);
            self.current_scene_pos = if delta.abs() < 0.002 {
                self.target_scene_index as f32
            } else {
                self.current_scene_pos + delta * rate
            };
            self.current_scene_pos
        };

        let last_idx = self.scenes.len() - 1;
        let idx_a = (scene_float.floor() as isize).clamp(0, last_idx as isize) as usize;
        let idx_b = (idx_a + 1).min(last_idx);
        let raw_blend = (scene_float - idx_a as f32).clamp(0.0, 1.0);
        let blend = raw_blend * raw_blend * (3.0 - 2.0 * raw_blend);

        let ground = {
            let sa = &self.scenes[idx_a];
            let sb = &self.scenes[idx_b];
            [
                mix(sa.ground_rgb[0], sb.ground_rgb[0], blend),
                mix(sa.ground_rgb[1], sb.ground_rgb[1], blend),
                mix(sa.ground_rgb[2], sb.ground_rgb[2], blend),
            ]
        };

        // Populate pre-allocated dense hold lookup tables (zero allocations).
        self.scratch_hold_a.fill(None);
        self.scratch_hold_b.fill(None);
        self.scratch_ordered.clear();

        let holds_a = &self.scenes[idx_a].holds;
        let holds_b = &self.scenes[idx_b].holds;

        for (hi, hold) in holds_a.iter().enumerate() {
            self.scratch_hold_a[hold.entity_idx] = Some(hi);
            self.scratch_ordered.push(hold.entity_idx);
        }
        for (hi, hold) in holds_b.iter().enumerate() {
            self.scratch_hold_b[hold.entity_idx] = Some(hi);
            if self.scratch_hold_a[hold.entity_idx].is_none() {
                self.scratch_ordered.push(hold.entity_idx);
            }
        }

        // Purely generic painter's sort over active union of holds (zero allocations).
        let hold_a_ref = &self.scratch_hold_a;
        let hold_b_ref = &self.scratch_hold_b;
        self.scratch_ordered.sort_by(|&ea, &eb| {
            let ha = hold_a_ref[ea]
                .map(|i| holds_a[i])
                .or_else(|| hold_b_ref[ea].map(|i| holds_b[i]));
            let hb = hold_a_ref[eb]
                .map(|i| holds_a[i])
                .or_else(|| hold_b_ref[eb].map(|i| holds_b[i]));
            match (ha, hb) {
                (Some(a), Some(b)) => compare_holds(&a, &b),
                _ => ea.cmp(&eb),
            }
        });

        // Estimate total candidate dots for balanced downsampling if a scene exceeds `max_instances`.
        let mut total_dots = 0usize;
        for &e_idx in &self.scratch_ordered {
            let ha = self.scratch_hold_a[e_idx].map(|i| holds_a[i]);
            let hb = self.scratch_hold_b[e_idx].map(|i| holds_b[i]);
            let form_idx = if blend >= 0.5 {
                hb.or(ha).map(|h| h.form_idx)
            } else {
                ha.or(hb).map(|h| h.form_idx)
            };
            if let Some(f_idx) = form_idx {
                if let Some(p_idx) = self.entities[e_idx].forms[f_idx].painting_idx {
                    total_dots += self.paintings[p_idx].count;
                }
            }
        }
        let stride_step = ((total_dots as f64 / self.max_instances as f64).ceil() as usize).max(1);

        let unit = w.min(h * (4.0 / 3.0));
        let cx = w * 0.5;
        let cy = h * 0.5;
        let base_radius = (unit / 260.0).max(1.6);
        let max_ribbon_sq = (unit * 0.08) * (unit * 0.08);
        let wake_active = self.pointer_energy > 0.003;
        let ptr_px = self.pointer_x * w;
        let ptr_py = self.pointer_y * h;
        let wake_radius = unit * if self.pointer_down { 0.24 } else { 0.17 };
        let wake_r2 = wake_radius * wake_radius;
        let wake_vel_px = self.pointer_vx * w * 0.032;
        let wake_vel_py = self.pointer_vy * h * 0.032;

        let ordered_len = self.scratch_ordered.len();
        for oi in 0..ordered_len {
            let e_idx = self.scratch_ordered[oi];
            let ha = self.scratch_hold_a[e_idx].map(|i| self.scenes[idx_a].holds[i]);
            let hb = self.scratch_hold_b[e_idx].map(|i| self.scenes[idx_b].holds[i]);

            let (mut presence, mut at_x, mut at_y, mut size, depth, form_idx, morph_arc) = match (ha, hb) {
                (Some(a), Some(b)) => (
                    mix(a.alpha, b.alpha, blend),
                    mix(a.at_x, b.at_x, blend),
                    mix(a.at_y, b.at_y, blend),
                    mix(a.size, b.size, blend),
                    mix(a.depth, b.depth, blend),
                    if blend >= 0.5 { b.form_idx } else { a.form_idx },
                    if a.form_idx != b.form_idx { (blend * PI).sin() } else { 0.0 },
                ),
                (Some(a), None) => (
                    a.alpha * (1.0 - blend),
                    a.at_x,
                    a.at_y,
                    a.size,
                    a.depth,
                    a.form_idx,
                    blend,
                ),
                (None, Some(b)) => (
                    b.alpha * blend,
                    b.at_x,
                    b.at_y,
                    b.size,
                    b.depth,
                    b.form_idx,
                    1.0 - blend,
                ),
                (None, None) => continue,
            };

            let ov = self.entity_overrides[e_idx];
            if ov.active {
                size *= ov.scale_mul;
                presence = (presence * ov.alpha_mul).clamp(0.0, 1.0);
                at_x += ov.offset_x;
                at_y += ov.offset_y;
            }

            if presence <= 0.008 {
                continue;
            }
            let ent = &self.entities[e_idx];
            let form = &ent.forms[form_idx];
            let Some(p_idx) = form.painting_idx else { continue };
            let Some(slot_idx) = form.prev_slot_idx else { continue };
            let cloud = &self.paintings[p_idx];

            let whole_swing = form.swings.iter().find(|s| s.part_index < 0);
            let whole_angle = whole_swing
                .map(|sw| (t * (2.0 * PI / sw.duration) + sw.phase).sin() * sw.angle)
                .unwrap_or(0.0);
            let cos_whole = whole_angle.cos();
            let sin_whole = whole_angle.sin();

            let sampled_count = (cloud.count + stride_step - 1) / stride_step;
            let prev_slot = &mut self.prev_slots[slot_idx];
            let had_prev = prev_slot.valid_len == sampled_count;

            let dot_radius_base = base_radius
                * (0.85 + ent.brush_scale * 1.15).clamp(0.85, 2.4)
                * size.max(0.01).sqrt().clamp(0.65, 1.5);

            let mut ent_min_x = f32::INFINITY;
            let mut ent_min_y = f32::INFINITY;
            let mut ent_max_x = f32::NEG_INFINITY;
            let mut ent_max_y = f32::NEG_INFINITY;
            let mut ent_emitted = false;

            let mut sample_idx = 0usize;
            let mut i = 0usize;
            while i < cloud.count && self.instance_count < self.max_instances {
                let mut lx = cloud.ux[i];
                let mut ly = cloud.uy[i];

                // 1. Per-part articulated swing (e.g. wingbeats).
                let pi = cloud.part[i] as i32;
                for sw in &form.swings {
                    if sw.part_index >= 0 && sw.part_index == pi {
                        let dx = lx - sw.about_x;
                        let dy = ly - sw.about_y;
                        let dist = dx.hypot(dy);
                        let a = (t * (2.0 * PI / sw.duration) + sw.phase - dist * sw.lag * 4.0)
                            .sin()
                            * sw.angle;
                        let ca = a.cos();
                        let sa = a.sin();
                        lx = sw.about_x + dx * ca - dy * sa;
                        ly = sw.about_y + dx * sa + dy * ca;
                    }
                }

                // 2. Whole-entity swing.
                if let Some(sw) = whole_swing {
                    let dx = lx - sw.about_x;
                    let dy = ly - sw.about_y;
                    lx = sw.about_x + dx * cos_whole - dy * sin_whole;
                    ly = sw.about_y + dx * sin_whole + dy * cos_whole;
                }

                // 3. Wrapping drift (`runs`).
                if let Some(ref runs) = form.runs {
                    lx += (t * runs.speed * runs.by_x) % 1.0;
                    if runs.round {
                        if lx < -0.5 {
                            lx += 1.0;
                        }
                        if lx > 0.5 {
                            lx -= 1.0;
                        }
                    }
                    ly += (t * runs.speed * runs.by_y) % cloud.aspect.max(0.01);
                }

                // 4. Parallax wave swells (`arrows` path).
                if form.has_wave_path {
                    let wave_phase = lx * 7.2 + t * form.wave_speed + depth * 3.1;
                    ly += wave_phase.sin() * 0.018;
                    lx += (wave_phase * 0.7).cos() * 0.008;
                }

                // 5. Swirl eddies (`arrows` swirl).
                for sw in &form.swirls {
                    let dx = lx - sw.at_x;
                    let dy = ly - sw.at_y;
                    let d = dx.hypot(dy);
                    let reach = sw.size * 1.4;
                    if d < reach && d > 1e-4 {
                        let falloff = 1.0 - d / reach;
                        let theta = t * sw.speed * 18.0 * falloff;
                        let ct = theta.cos();
                        let st = theta.sin();
                        lx = sw.at_x + dx * ct - dy * st;
                        ly = sw.at_y + dx * st + dy * ct;
                    }
                }

                // 6. Painterly wind-stream dispersion during scene morphs.
                let seed_byte = cloud.seed_byte[i];
                let seed_norm = seed_byte as f32 / 255.0;
                if morph_arc > 0.001 {
                    let stream_angle = seed_norm * 6.283_185_5 + (i % 7) as f32 * 0.45;
                    let swirl_lift = morph_arc * (0.14 + seed_norm * 0.22);
                    lx += (stream_angle + t * 0.7).cos() * swirl_lift;
                    ly += (stream_angle * 1.3 - t * 0.5).sin() * swirl_lift * 0.65
                        - morph_arc * 0.04;
                }

                let mut px = cx + (at_x + lx * size) * unit;
                let mut py = cy + (at_y + ly * size) * unit;

                // 7. Interactive pointer / touch wind-wake (parts and curls brushstrokes organically).
                if wake_active {
                    let dx = px - ptr_px;
                    let dy = py - ptr_py;
                    let d2 = dx * dx + dy * dy;
                    if d2 < wake_r2 && d2 > 1e-4 {
                        let d = d2.sqrt();
                        let u = 1.0 - d / wake_radius;
                        let falloff = u * u * (3.0 - 2.0 * u);
                        let depth_gain = (1.12 - depth.clamp(-0.3, 1.0) * 0.45).clamp(0.45, 1.25);
                        let organic = 0.78 + seed_norm * 0.44;
                        let strength = falloff * self.pointer_energy * depth_gain * organic;
                        let nx = dx / d;
                        let ny = dy / d;
                        let push = unit * 0.055 * strength;
                        let curl_dir = if (seed_byte & 1) == 0 { 1.0 } else { -0.65 };
                        let curl = unit * 0.022 * strength * curl_dir;
                        px += nx * push - ny * curl + wake_vel_px * strength;
                        py += ny * push + nx * curl + wake_vel_py * strength;
                    }
                }

                let (p0x, p0y) = if had_prev {
                    let old = prev_slot.positions[sample_idx];
                    let dx = px - old[0];
                    let dy = py - old[1];
                    if dx * dx + dy * dy > max_ribbon_sq {
                        (px, py)
                    } else {
                        (old[0], old[1])
                    }
                } else {
                    (px, py)
                };
                prev_slot.positions[sample_idx] = [px, py];

                let alpha_byte = ((cloud.a[i] as f32 / 255.0) * presence * 255.0)
                    .round()
                    .clamp(0.0, 255.0) as u8;
                let radius = dot_radius_base * cloud.size_scale[i];

                // Track exact same-frame entity bounding box in viewport pixels (zero alloc).
                ent_min_x = ent_min_x.min(px - radius);
                ent_min_y = ent_min_y.min(py - radius);
                ent_max_x = ent_max_x.max(px + radius);
                ent_max_y = ent_max_y.max(py + radius);
                ent_emitted = true;

                // Pack 32 bytes matching `brushwork_strokes.wgsl` InstanceIn layout.
                self.instance_bytes.extend_from_slice(&p0x.to_le_bytes());
                self.instance_bytes.extend_from_slice(&p0y.to_le_bytes());
                self.instance_bytes.extend_from_slice(&px.to_le_bytes());
                self.instance_bytes.extend_from_slice(&py.to_le_bytes());
                self.instance_bytes.extend_from_slice(&radius.to_le_bytes());
                self.instance_bytes.extend_from_slice(&depth.to_le_bytes());
                self.instance_bytes.push(cloud.r[i]);
                self.instance_bytes.push(cloud.g[i]);
                self.instance_bytes.push(cloud.b[i]);
                self.instance_bytes.push(alpha_byte);
                self.instance_bytes.push(cloud.elong_byte[i]);
                self.instance_bytes.push(cloud.angle_byte[i]);
                self.instance_bytes.push(seed_byte);
                self.instance_bytes.push(255);

                self.instance_count += 1;
                sample_idx += 1;
                i += stride_step;
            }

            prev_slot.valid_len = sample_idx;
            if ent_emitted {
                self.entity_bounds[e_idx] = BrushworkEntityBounds {
                    entity_index: e_idx as u32,
                    visible: 1,
                    min_x: ent_min_x,
                    min_y: ent_min_y,
                    max_x: ent_max_x,
                    max_y: ent_max_y,
                    depth,
                    presence,
                };
            }
        }

        self.params_f32 = pack_params(ground);
        self.active_scene_index = if blend >= 0.5 { idx_b } else { idx_a };
        BrushworkStepSummary {
            instance_count: self.instance_count,
            scene_index: self.active_scene_index,
        }
    }
}

/// Purely generic painter's order comparator:
/// 1. Farthest `depth` drawn first (`depth` descending)
/// 2. Explicit `order` ascending
/// 3. Larger `size` backdrop behind smaller foreground subject (`size` descending)
/// 4. Deterministic `entity_idx` ascending
fn compare_holds(lhs: &SceneHold, rhs: &SceneHold) -> std::cmp::Ordering {
    if (lhs.depth - rhs.depth).abs() > 1e-4 {
        rhs.depth.total_cmp(&lhs.depth)
    } else if lhs.order != rhs.order {
        lhs.order.cmp(&rhs.order)
    } else if (lhs.size - rhs.size).abs() > 1e-4 {
        rhs.size.total_cmp(&lhs.size)
    } else {
        lhs.entity_idx.cmp(&rhs.entity_idx)
    }
}

fn pack_params(ground: [f32; 3]) -> [f32; BRUSHWORK_PARAMS_F32_COUNT] {
    [
        ground[0], ground[1], ground[2], 0.35, // ground_rgb + darker
        0.25, -0.25, 1.35, 0.18, // smaller, dark_from, dark_over, glow
    ]
}

fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

fn num_f32(val: Option<&Value>, fallback: f32) -> f32 {
    val.and_then(Value::as_f64).map(|v| v as f32).unwrap_or(fallback)
}

fn parse_hex_color(hex: &str) -> [f32; 3] {
    let clean = hex.trim().trim_start_matches('#');
    if clean.len() == 6 {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn brushwork_engine_decodes_morphs_and_packs_32_byte_instances_deterministically() {
        let book = serde_json::json!({
            "name": "GenericUnit",
            "palette": { "ground": "#0e121c" },
            "paintings": {
                "subject_a": {
                    "width": 100, "height": 100,
                    "palette": ["#e8c47a", "#c85a3a"],
                    "x": [40, 50, 60], "y": [40, 50, 60],
                    "c": [0, 1, 0], "p": [0, 0, 0], "a": [15, 45, 75], "w": [120, 140, 160], "rl": [10, 14, 18]
                },
                "subject_b": {
                    "width": 100, "height": 100,
                    "palette": ["#f6f1e6"],
                    "x": [30, 70], "y": [25, 25],
                    "c": [0, 0], "p": [0, 0], "a": [0, 90], "w": [130, 130], "rl": [12, 12]
                }
            },
            "entities": {
                "alpha": { "brush": 0.8, "forms": { "main": { "painting": "subject_a" } } },
                "beta": { "brush": 0.8, "forms": { "lifting": { "painting": "subject_b" } } }
            },
            "scenes": [
                { "name": "first", "holds": { "alpha": { "as": "main", "at": [0.0, 0.0], "size": 0.7 } } },
                { "name": "second", "holds": { "beta": { "as": "lifting", "at": [0.0, 0.0], "size": 0.7 } } }
            ]
        });
        let bytes = serde_json::to_vec(&book).unwrap();
        let mut eng = BrushworkEngine::from_book_json_bytes(&bytes, 1024).unwrap();
        assert_eq!(eng.scene_names(), vec!["first", "second"]);
        assert_eq!(eng.total_painting_dots(), 5);

        let s0 = eng.step(0.0, 1.0 / 60.0, 640.0, 480.0, None, Some(0.0), false);
        assert_eq!(s0.scene_index, 0);
        assert_eq!(s0.instance_count, 3);
        assert_eq!(eng.instance_bytes().len(), 3 * BRUSHWORK_INSTANCE_STRIDE_BYTES);

        let smid = eng.step(0.5, 1.0 / 60.0, 640.0, 480.0, None, Some(0.5), false);
        assert_eq!(smid.instance_count, 5);

        let s1 = eng.step(1.0, 1.0 / 60.0, 640.0, 480.0, None, Some(1.0), false);
        assert_eq!(s1.scene_index, 1);
        assert_eq!(s1.instance_count, 2);
        assert_eq!(eng.active_scene_name(), "second");
    }

    #[test]
    fn pointer_wind_wake_parts_nearby_strokes_and_decays_cleanly() {
        let book = serde_json::json!({
            "name": "WakeUnit",
            "paintings": {
                "field": {
                    "width": 100, "height": 100,
                    "palette": ["#ffffff"],
                    "x": [52, 95], "y": [50, 95],
                    "c": [0, 0]
                }
            },
            "entities": {
                "field": { "brush": 0.6, "forms": { "main": { "painting": "field" } } }
            },
            "scenes": [
                { "name": "s", "holds": { "field": { "as": "main", "at": [0.0, 0.0], "size": 1.0 } } }
            ]
        });
        let bytes = serde_json::to_vec(&book).unwrap();
        let mut eng = BrushworkEngine::from_book_json_bytes(&bytes, 1024).unwrap();

        let read_p1 = |buf: &[u8], idx: usize| -> (f32, f32) {
            let off = idx * BRUSHWORK_INSTANCE_STRIDE_BYTES;
            let x = f32::from_le_bytes(buf[off + 8..off + 12].try_into().unwrap());
            let y = f32::from_le_bytes(buf[off + 12..off + 16].try_into().unwrap());
            (x, y)
        };

        eng.step(0.0, 1.0 / 60.0, 640.0, 480.0, None, Some(0.0), false);
        let rest_near = read_p1(eng.instance_bytes(), 0);
        let rest_far = read_p1(eng.instance_bytes(), 1);

        eng.set_pointer(0.5, 0.5, true, true);
        for f in 1..=10 {
            eng.step(f as f64 / 60.0, 1.0 / 60.0, 640.0, 480.0, None, Some(0.0), false);
        }
        let pushed_near = read_p1(eng.instance_bytes(), 0);
        let pushed_far = read_p1(eng.instance_bytes(), 1);

        let near_delta = (pushed_near.0 - rest_near.0).hypot(pushed_near.1 - rest_near.1);
        let far_delta = (pushed_far.0 - rest_far.0).hypot(pushed_far.1 - rest_far.1);
        assert!(near_delta > 8.0, "nearby stroke should part significantly (delta={near_delta})");
        assert!(far_delta < 0.01, "distant stroke should stay untouched (delta={far_delta})");

        eng.set_pointer(0.5, 0.5, false, false);
        for f in 11..=180 {
            eng.step(f as f64 / 60.0, 1.0 / 60.0, 640.0, 480.0, None, Some(0.0), false);
        }
        let settled_near = read_p1(eng.instance_bytes(), 0);
        let settled_delta = (settled_near.0 - rest_near.0).hypot(settled_near.1 - rest_near.1);
        assert!(settled_delta < 0.5, "stroke should settle back to rest after release (delta={settled_delta})");
    }

    #[test]
    fn entity_bounds_track_moving_entities_and_overrides_are_strictly_reversible() {
        let book = serde_json::json!({
            "name": "AuthoringProof",
            "paintings": {
                "bird": {
                    "width": 100, "height": 100,
                    "palette": ["#ffffff"],
                    "x": [40, 60], "y": [40, 60],
                    "c": [0, 0]
                }
            },
            "entities": {
                "gull": {
                    "brush": 0.5,
                    "forms": {
                        "glide": {
                            "painting": "bird",
                            "runs": { "by": [1.0, 0.0], "speed": 0.25, "round": true }
                        }
                    }
                }
            },
            "scenes": [
                {
                    "name": "flight",
                    "holds": {
                        "gull": { "as": "glide", "at": [0.0, 0.0], "size": 0.5 }
                    }
                }
            ]
        });
        let bytes = serde_json::to_vec(&book).unwrap();
        let mut eng = BrushworkEngine::from_book_json_bytes(&bytes, 256).unwrap();

        assert_eq!(eng.entity_ids(), vec!["gull"]);
        eng.step(0.0, 1.0 / 60.0, 640.0, 480.0, None, Some(0.0), false);
        let base_bounds = eng.entity_bounds()[0];
        let base_bytes = eng.instance_bytes().to_vec();
        assert_eq!(base_bounds.visible, 1);
        assert!(base_bounds.max_x > base_bounds.min_x);
        assert!(base_bounds.max_y > base_bounds.min_y);

        // Moving entity bounds shift across time
        eng.step(1.0, 1.0 / 60.0, 640.0, 480.0, None, Some(0.0), false);
        let moved_bounds = eng.entity_bounds()[0];
        assert!(
            (moved_bounds.min_x - base_bounds.min_x).abs() > 5.0,
            "moving gull bounds should shift over 1s ({:?} -> {:?})",
            base_bounds,
            moved_bounds
        );

        // Apply temporary authoring override at t=0: shift & double scale
        eng.step(0.0, 1.0 / 60.0, 640.0, 480.0, None, Some(0.0), false);
        let baseline_at_t0 = eng.instance_bytes().to_vec();
        let base_bounds_t0 = eng.entity_bounds()[0];
        assert!(eng.set_entity_override(0, 2.0, 0.75, 0.15, -0.1));
        eng.step(0.0, 1.0 / 60.0, 640.0, 480.0, None, Some(0.0), false);
        let edited_bounds = eng.entity_bounds()[0];
        let base_w = base_bounds_t0.max_x - base_bounds_t0.min_x;
        let edited_w = edited_bounds.max_x - edited_bounds.min_x;
        assert!(edited_w > base_w * 1.4, "scale_mul=2.0 should noticeably expand bounds ({base_w} -> {edited_w})");
        assert!(edited_bounds.min_x > base_bounds_t0.min_x, "positive offset_x should shift bounds right");
        assert_ne!(eng.instance_bytes(), baseline_at_t0.as_slice());

        // Clear override and re-evaluate at the exact same timestamp -> exact bounds & instances restored
        assert!(eng.clear_entity_override(0));
        eng.step(0.0, 1.0 / 60.0, 640.0, 480.0, None, Some(0.0), false);
        eng.step(0.0, 1.0 / 60.0, 640.0, 480.0, None, Some(0.0), false);
        assert_eq!(eng.entity_bounds()[0], base_bounds_t0);
        assert_eq!(eng.instance_bytes(), base_bytes.as_slice());
    }
}
