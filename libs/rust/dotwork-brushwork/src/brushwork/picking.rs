//! Brushwork stroke-accurate hit-testing (`pick_entity`), live overrides, pointer wake, and transition controls.

use std::collections::BTreeMap;
use std::f32::consts::PI;

use serde_json::Value;

use super::looks::{
    parse_color_value, parse_hex_color_strict, resolve_preview_look_overlay, BaseBookLook,
};
use super::passage::Choice;
use super::transition::TransitionSettings;
use super::{
    depth_radius, mix, pack_params_full, smoothstep, BrushworkEngine, BrushworkEntityBounds,
    BrushworkEntityOverride, BrushworkEntityRange, BRUSHWORK_INSTANCE_STRIDE_BYTES,
    BRUSHWORK_MAX_PICK_TOLERANCE_PX, BRUSHWORK_PARAMS_F32_COUNT,
};

impl BrushworkEngine {
    /// Stable entity IDs declared by the loaded Brushwork book, indexed by `entity_index`.
    pub fn entity_ids(&self) -> Vec<&str> {
        self.entities.iter().map(|e| e.id.as_str()).collect()
    }

    /// Same-frame evaluated viewport-pixel bounds for every entity from the latest [`Self::step`].
    pub fn entity_bounds(&self) -> &[BrushworkEntityBounds] {
        &self.entity_bounds
    }

    /// Draw-order instance runs per emitted entity from the latest [`Self::step`] (back to front).
    pub fn entity_ranges(&self) -> &[BrushworkEntityRange] {
        &self.entity_ranges
    }

    /// Stable book id of `entity_index`.
    pub fn entity_id(&self, entity_index: usize) -> Option<&str> {
        self.entities.get(entity_index).map(|e| e.id.as_str())
    }

    /// `entity_index` of the entity with stable book id `id`.
    pub fn entity_index_of(&self, id: &str) -> Option<usize> {
        self.entities.iter().position(|e| e.id == id)
    }

    /// The entity whose visible stroke is under viewport pixel `(x, y)` in the latest frame.
    ///
    /// A stroke's footprint is the core capsule `brushwork_strokes.wgsl` draws (no glow or AA):
    /// its depth-shrunk radius about a rest dab along its painted angle, or, once moving, about
    /// its ribbon with the shader's capped half length. Instances are searched in reverse draw order and the topmost one that covers the
    /// point wins; strokes with a zero alpha byte are skipped, so a gap or a hidden stroke in an
    /// upper layer lets a lower layer be hit. Failing any cover, the stroke nearest outside its
    /// footprint within `tolerance` px (clamped to [`BRUSHWORK_MAX_PICK_TOLERANCE_PX`]) wins, the
    /// topmost on a tie. `None` when nothing is that close or the point is not finite.
    pub fn pick_entity(&self, x: f32, y: f32, tolerance: f32) -> Option<usize> {
        if !(x.is_finite() && y.is_finite()) {
            return None;
        }
        let tolerance = if tolerance.is_finite() {
            tolerance.clamp(0.0, BRUSHWORK_MAX_PICK_TOLERANCE_PX)
        } else {
            0.0
        };
        let smaller = self.params_f32[4];
        let dark_from = self.params_f32[5];
        let dark_over = self.params_f32[6].max(0.05);
        let mut best: Option<(f32, usize)> = None;
        for range in self.entity_ranges.iter().rev() {
            let e_idx = range.entity_index as usize;
            if range.count > 16 {
                if let Some(b) = self.entity_bounds.get(e_idx) {
                    if b.visible != 0 {
                        let pad = tolerance + 4.0;
                        if x < b.min_x - pad || x > b.max_x + pad || y < b.min_y - pad || y > b.max_y + pad {
                            continue;
                        }
                    }
                }
            }
            let first = range.first as usize;
            let end = first + range.count as usize;
            for k in (first..end).rev() {
                let off = k * BRUSHWORK_INSTANCE_STRIDE_BYTES;
                let Some(c) = self.instance_bytes.get(off..off + BRUSHWORK_INSTANCE_STRIDE_BYTES) else {
                    continue;
                };
                if c[27] == 0 {
                    continue;
                }
                let f = |o: usize| f32::from_le_bytes([c[o], c[o + 1], c[o + 2], c[o + 3]]);
                // The core capsule of `brushwork_strokes.wgsl` (no glow / AA pad).
                let radius = depth_radius(f(16), f(20), smaller, dark_from, dark_over);
                let (p0x, p0y, p1x, p1y) = (f(0), f(4), f(8), f(12));
                let (sx, sy) = (p1x - p0x, p1y - p0y);
                let seg_len = sx.hypot(sy);
                let bend_px = f(32);
                let raw_moving = f(36);
                let moving = if raw_moving > 0.0 {
                    raw_moving.clamp(0.0, 1.0)
                } else {
                    smoothstep(0.15, 0.85, seg_len)
                };
                let rest_half = radius * (0.28 + f32::from(c[28]) / 255.0 * 1.05);
                let move_half = (seg_len * 0.5 + radius * 0.2).min(radius * 4.5);
                let half = mix(rest_half, move_half, moving);
                let cx = mix(p1x, (p0x + p1x) * 0.5, moving);
                let cy = mix(p1y, (p0y + p1y) * 0.5, moving);
                let bend = moving * bend_px;
                let reach = half + radius + bend.abs() + tolerance;
                if (x - cx).powi(2) + (y - cy).powi(2) > reach * reach {
                    continue;
                }
                let (rs, rk) = (f32::from(c[29]) / 255.0 * PI).sin_cos();
                let (dx, dy) = if moving > 0.001 && seg_len > 1e-4 {
                    let mdx = sx / seg_len;
                    let mdy = sy / seg_len;
                    let tx = mix(rk, mdx, moving);
                    let ty = mix(rs, mdy, moving);
                    let tl = tx.hypot(ty);
                    if tl > 1e-5 { (tx / tl, ty / tl) } else { (mdx, mdy) }
                } else {
                    (rk, rs)
                };
                let gap = if bend.abs() < 1e-4 {
                    segment_distance_sq(x, y, cx - dx * half, cy - dy * half, cx + dx * half, cy + dy * half)
                        .sqrt()
                        - radius
                } else {
                    // The shader's bent core: in the stroke's frame (x along `dir`, y along its
                    // left normal), the tail half falls off by `bend * u^2`.
                    let (ox, oy) = (x - cx, y - cy);
                    let local_x = ox * dx + oy * dy;
                    let local_y = -ox * dy + oy * dx;
                    let qx = (local_x.abs() - half).max(0.0);
                    let u = (0.5 - local_x / seg_len.max(0.35)).clamp(0.0, 1.0);
                    let qy = local_y - bend * u * u;
                    qx.hypot(qy) - radius
                };
                if gap <= 0.0 {
                    return Some(e_idx);
                }
                if gap <= tolerance && best.is_none_or(|(g, _)| gap < g) {
                    best = Some((gap, e_idx));
                }
            }
        }
        best.map(|(_, idx)| idx)
    }

    /// Applies a reversible temporary override to `entity_index` without mutating authored scenes.
    ///
    /// A changed override forgets that entity's previous stroke places (and only that entity's), so
    /// the next frame sets its strokes down whole instead of ribboning them across the edit.
    pub fn set_entity_override(
        &mut self,
        entity_index: usize,
        scale_mul: f32,
        alpha_mul: f32,
        offset_x: f32,
        offset_y: f32,
    ) -> bool {
        let Some(&before) = self.entity_overrides.get(entity_index) else {
            return false;
        };
        let next = BrushworkEntityOverride {
            active: true,
            scale_mul: if scale_mul.is_finite() {
                scale_mul.clamp(0.05, 8.0)
            } else {
                1.0
            },
            alpha_mul: if alpha_mul.is_finite() {
                alpha_mul.clamp(0.0, 2.0)
            } else {
                1.0
            },
            offset_x: if offset_x.is_finite() { offset_x } else { 0.0 },
            offset_y: if offset_y.is_finite() { offset_y } else { 0.0 },
            rotation_rad: before.rotation_rad,
            depth_offset: before.depth_offset,
            visible: before.visible,
            highlight_keep: before.highlight_keep,
            highlight_hide: before.highlight_hide,
            highlight_dim: before.highlight_dim,
            brush_override: before.brush_override,
            dots_override: before.dots_override,
        };
        self.entity_overrides[entity_index] = next;
        if next != before {
            self.forget_entity_trails(entity_index);
        }
        true
    }

    /// Applies a full `ActorTransformOverride` (`scale`, `alpha`, `offset_x`, `offset_y`, `rotation_rad`)
    /// from portable `behavior.js` scripts or Studio authoring tools.
    pub fn set_actor_transform(
        &mut self,
        id: &str,
        scale_mul: f32,
        alpha_mul: f32,
        offset_x: f32,
        offset_y: f32,
        rotation_rad: f32,
    ) -> bool {
        let Some(entity_index) = self.entity_index_of(id) else {
            return false;
        };
        let before = self.entity_overrides[entity_index];
        let next = BrushworkEntityOverride {
            active: true,
            scale_mul: if scale_mul.is_finite() {
                scale_mul.clamp(0.05, 8.0)
            } else {
                1.0
            },
            alpha_mul: if alpha_mul.is_finite() {
                alpha_mul.clamp(0.0, 2.0)
            } else {
                1.0
            },
            offset_x: if offset_x.is_finite() { offset_x } else { 0.0 },
            offset_y: if offset_y.is_finite() { offset_y } else { 0.0 },
            rotation_rad: if rotation_rad.is_finite() { rotation_rad } else { 0.0 },
            depth_offset: before.depth_offset,
            visible: before.visible,
            highlight_keep: before.highlight_keep,
            highlight_hide: before.highlight_hide,
            highlight_dim: before.highlight_dim,
            brush_override: before.brush_override,
            dots_override: before.dots_override,
        };
        self.entity_overrides[entity_index] = next;
        if next != before {
            self.forget_entity_trails(entity_index);
        }
        true
    }

    /// Updates the declarative 16-float `PaintStyle` tail of `BrushworkParams` (`params_f32[8..24]`).
    pub fn set_paint_style_params(&mut self, style16: &[f32; 16]) {
        self.paint_style_params = *style16;
        self.params_f32[8..24].copy_from_slice(style16);
    }

    /// [`Self::set_entity_override`] for the entity with stable book id `id`; `false` if unknown.
    pub fn set_entity_override_by_id(
        &mut self,
        id: &str,
        scale_mul: f32,
        alpha_mul: f32,
        offset_x: f32,
        offset_y: f32,
    ) -> bool {
        match self.entity_index_of(id) {
            Some(idx) => self.set_entity_override(idx, scale_mul, alpha_mul, offset_x, offset_y),
            None => false,
        }
    }

    /// Live preview of one swirl's speed and dab width: scene `scene` → its hold keyed `id` → that
    /// hold's form → the swirl at original `arrows[arrow_index]`. Only a swirl whose Arrow says a
    /// single-value `size` opts in. `time` is the engine moment; the eddy keeps the turn it has
    /// reached there, so speed edits (zero and reversal included) never jump. Forms are shared, so
    /// every scene holding the same form sees the preview. The authored book is never touched.
    /// Returns `false`, changing nothing, for any unknown target or non-finite / non-positive
    /// width, non-finite speed or non-finite / negative time.
    pub fn set_swirl(&mut self, scene: usize, id: &str, arrow_index: usize, speed: f64, width: f64, time: f64) -> bool {
        if !(speed.is_finite() && width.is_finite() && width > 0.0 && time.is_finite() && time >= 0.0) {
            return false;
        }
        let (speed, width, time) = (speed as f32, width as f32, time as f32);
        if !(speed.is_finite() && width.is_finite() && width > 0.0 && time.is_finite()) {
            return false;
        }
        let Some(sc) = self.scenes.get(scene) else { return false };
        let Some(hold) = sc.holds.iter().find(|h| self.entities.get(h.entity_idx).is_some_and(|e| e.id == id)) else {
            return false;
        };
        let (e_idx, f_idx) = (hold.entity_idx, hold.form_idx);
        let Some(form) = self.entities.get_mut(e_idx).and_then(|e| e.forms.get_mut(f_idx)) else {
            return false;
        };
        let guide = form.streams.as_mut().and_then(|s| s.guides.iter_mut().find(|g| g.previewable(arrow_index)));
        match guide {
            Some(g) => {
                g.preview(speed, width, f64::from(time));
                true
            }
            None => false,
        }
    }

    /// Clears a temporary override for `entity_index`, restoring authored scene values immediately.
    pub fn clear_entity_override(&mut self, entity_index: usize) -> bool {
        let Some(slot) = self.entity_overrides.get_mut(entity_index) else {
            return false;
        };
        let was_set = *slot != BrushworkEntityOverride::default();
        *slot = BrushworkEntityOverride::default();
        if was_set {
            self.forget_entity_trails(entity_index);
        }
        true
    }

    /// Clears all active temporary entity overrides.
    pub fn clear_all_entity_overrides(&mut self) {
        for idx in 0..self.entity_overrides.len() {
            self.clear_entity_override(idx);
        }
    }

    fn apply_base_look(&mut self, look: BaseBookLook) {
        self.default_ground = look.ground_rgb;
        self.paint_style_params = look.paint_style_params;
        self.depth_params = look.depth_params;
        self.glow = look.glow;
        self.look_wide_by = look.wide_by;
        self.look_strength = look.strength;
        self.look_vary = look.vary;
        let scene_ground = self
            .scenes
            .get(self.active_scene_index)
            .and_then(|s| s.ground_rgb)
            .unwrap_or(self.default_ground);
        self.params_f32 = pack_params_full(
            scene_ground,
            self.depth_params,
            self.glow,
            &self.paint_style_params,
        );
    }

    /// Rebuilds the precomputed fixed-capacity zero-alloc role remap table from durable + preview
    /// role overrides matched against authored `book.roleDefaults` (or `book.palette` fallback).
    fn rebuild_role_remap_table(&mut self) {
        self.role_remaps.clear();
        if self.role_defaults.is_empty()
            || (self.durable_role_overrides.is_empty() && self.preview_role_overrides.is_empty())
        {
            return;
        }
        for (role, from_rgb) in &self.role_defaults {
            let target = match self.preview_role_overrides.get(role) {
                Some(Some(rgb)) => Some(*rgb),
                Some(None) => None,
                None => self.durable_role_overrides.get(role).copied(),
            };
            if let Some(to_rgb) = target {
                self.role_remaps.push(*from_rgb, to_rgb);
            }
        }
    }

    /// Installs or clears a durable runtime theme role colour override (`hex: None` or empty
    /// clears that role). Durable overrides survive [`Self::clear_preview_patch`].
    pub fn set_role_override(&mut self, role: &str, hex: Option<&str>) -> Result<(), String> {
        let key = role.trim();
        if key.is_empty() {
            return Err("role name must not be empty".to_string());
        }
        let cleaned = hex.map(str::trim).filter(|s| !s.is_empty());
        match cleaned {
            None => {
                self.durable_role_overrides.remove(key);
            }
            Some(s) => {
                let rgb = parse_hex_color_strict(s).ok_or_else(|| {
                    format!("role override \"{key}\" must be a valid hex color string")
                })?;
                self.durable_role_overrides.insert(key.to_string(), rgb);
            }
        }
        self.rebuild_role_remap_table();
        Ok(())
    }

    /// Clears all durable runtime theme role colour overrides.
    pub fn clear_role_overrides(&mut self) {
        self.durable_role_overrides.clear();
        self.rebuild_role_remap_table();
    }

    /// Transactionally applies a live Studio preview patch (entity placement/visibility/brush/dots
    /// overrides + live paint-surface look knobs + live theme role colour remaps) with
    /// **all-or-nothing** validation and zero engine rebuilds.
    ///
    /// Supported patch shape:
    /// - `replace`: optional bool (default `true` — clears unmentioned entity/role overrides)
    /// - `look`: optional object of concrete native surface knobs (overlaid onto authored look),
    ///   or `null` to restore authored look
    /// - `roles`: optional map `{ "<role>": "#rrggbb" | [r, g, b] | null }`, or `null` to clear
    ///   preview role overrides
    /// - `entities`: optional map `{ "<entityId>": { offsetX, offsetY, scaleMul, alphaMul,
    ///   rotationRad, depthOffset, visible, brush, dots } }`
    ///
    /// On any validation error (unknown entity ID, invalid key, non-finite number, bad type),
    /// returns `Err(...)` leaving the engine completely unchanged.
    pub fn apply_preview_patch(&mut self, patch: &Value) -> Result<(), String> {
        let Some(obj) = patch.as_object() else {
            return Err("preview patch must be a JSON object".to_string());
        };
        for k in obj.keys() {
            if !matches!(k.as_str(), "look" | "entities" | "roles" | "replace") {
                return Err(format!("unknown preview patch key \"{k}\""));
            }
        }
        let replace = match obj.get("replace") {
            None | Some(Value::Null) => true,
            Some(Value::Bool(b)) => *b,
            Some(_) => return Err("preview patch \"replace\" must be a boolean".to_string()),
        };

        // 1. Validate `look` overlay completely before mutating state.
        let next_look: Option<BaseBookLook> = match obj.get("look") {
            None => None,
            Some(Value::Null) => Some(self.authored_look),
            Some(Value::Object(look_map)) => Some(resolve_preview_look_overlay(
                &self.authored_look_raw,
                self.authored_look,
                self.authored_transparent,
                look_map,
            )?),
            Some(_) => {
                return Err("preview patch \"look\" must be an object or null".to_string());
            }
        };

        // 1b. Validate `roles` overlay completely before mutating state.
        let next_roles: Option<BTreeMap<String, Option<[f32; 3]>>> = match obj.get("roles") {
            None => None,
            Some(Value::Null) => Some(BTreeMap::new()),
            Some(Value::Object(roles_map)) => {
                let mut parsed = BTreeMap::new();
                for (rk, rv) in roles_map {
                    if rv.is_null()
                        || rv.as_str().is_some_and(|s| s.trim().is_empty())
                    {
                        parsed.insert(rk.clone(), None);
                    } else if let Some(rgb) = parse_color_value(rv) {
                        parsed.insert(rk.clone(), Some(rgb));
                    } else {
                        return Err(format!(
                            "preview role \"{rk}\" must be a valid hex color string, [r, g, b] array, or null"
                        ));
                    }
                }
                Some(parsed)
            }
            Some(_) => {
                return Err("preview patch \"roles\" must be an object or null".to_string());
            }
        };

        // 2. Validate `entities` overrides completely before mutating state.
        let mut parsed_entities: Vec<(usize, BrushworkEntityOverride)> = Vec::new();
        if let Some(ent_val) = obj.get("entities").filter(|v| !v.is_null()) {
            let Some(ent_map) = ent_val.as_object() else {
                return Err("preview patch \"entities\" must be an object".to_string());
            };
            parsed_entities.reserve(ent_map.len());
            for (eid, ev) in ent_map {
                let Some(idx) = self.entity_index_of(eid) else {
                    return Err(format!("preview patch references unknown entity \"{eid}\""));
                };
                if ev.is_null() {
                    parsed_entities.push((idx, BrushworkEntityOverride::default()));
                    continue;
                }
                let Some(eobj) = ev.as_object() else {
                    return Err(format!("preview patch for entity \"{eid}\" must be an object or null"));
                };
                let mut next = if replace {
                    BrushworkEntityOverride::default()
                } else {
                    self.entity_overrides[idx]
                };
                next.active = true;
                for (k, v) in eobj {
                    if v.is_null() {
                        match k.as_str() {
                            "visible" => next.visible = None,
                            "highlightKeep" => next.highlight_keep = false,
                            "highlightHide" => next.highlight_hide = false,
                            "highlightDim" => next.highlight_dim = false,
                            "brush" => next.brush_override = None,
                            "dots" => next.dots_override = None,
                            "offsetX" => next.offset_x = 0.0,
                            "offsetY" => next.offset_y = 0.0,
                            "scaleMul" => next.scale_mul = 1.0,
                            "alphaMul" => next.alpha_mul = 1.0,
                            "rotationRad" => next.rotation_rad = 0.0,
                            "depthOffset" => next.depth_offset = 0.0,
                            _ => return Err(format!("unknown entity preview key \"{k}\" on \"{eid}\"")),
                        }
                        continue;
                    }
                    let req_f32 = |field: &str| -> Result<f32, String> {
                        v.as_f64()
                            .filter(|n| n.is_finite())
                            .map(|n| n as f32)
                            .filter(|n| n.is_finite())
                            .ok_or_else(|| format!("entity \"{eid}\" preview \"{field}\" must be a finite f32"))
                    };
                    match k.as_str() {
                        "offsetX" => next.offset_x = req_f32("offsetX")?.clamp(-1e6, 1e6),
                        "offsetY" => next.offset_y = req_f32("offsetY")?.clamp(-1e6, 1e6),
                        "scaleMul" => next.scale_mul = req_f32("scaleMul")?.clamp(0.05, 8.0),
                        "alphaMul" => next.alpha_mul = req_f32("alphaMul")?.clamp(0.0, 1000.0),
                        "rotationRad" => next.rotation_rad = req_f32("rotationRad")?.clamp(-1e6, 1e6),
                        "depthOffset" => next.depth_offset = req_f32("depthOffset")?.clamp(-1e6, 1e6),
                        "visible" => {
                            let b = v.as_bool().ok_or_else(|| {
                                format!("entity \"{eid}\" preview \"visible\" must be a boolean")
                            })?;
                            next.visible = Some(b);
                        }
                        "highlightKeep" => {
                            let b = v.as_bool().ok_or_else(|| {
                                format!("entity \"{eid}\" preview \"highlightKeep\" must be a boolean")
                            })?;
                            next.highlight_keep = b;
                        }
                        "highlightHide" => {
                            let b = v.as_bool().ok_or_else(|| {
                                format!("entity \"{eid}\" preview \"highlightHide\" must be a boolean")
                            })?;
                            next.highlight_hide = b;
                        }
                        "highlightDim" => {
                            let b = v.as_bool().ok_or_else(|| {
                                format!("entity \"{eid}\" preview \"highlightDim\" must be a boolean")
                            })?;
                            next.highlight_dim = b;
                        }
                        "brush" => next.brush_override = Some(req_f32("brush")?.clamp(0.0, 2.0)),
                        "dots" => {
                            let n = v.as_f64().filter(|f| f.is_finite() && *f >= 1.0).ok_or_else(|| {
                                format!("entity \"{eid}\" preview \"dots\" must be a positive finite number")
                            })?;
                            next.dots_override = Some(n.round() as usize);
                        }
                        _ => return Err(format!("unknown entity preview key \"{k}\" on \"{eid}\"")),
                    }
                }
                parsed_entities.push((idx, next));
            }
        }

        // 3. Commit atomically (zero partial failures possible below this point).
        if let Some(look) = next_look {
            self.apply_base_look(look);
        }
        if let Some(roles_patch) = next_roles {
            if replace || obj.get("roles").is_some_and(Value::is_null) {
                self.preview_role_overrides = roles_patch;
            } else {
                for (rk, rv) in roles_patch {
                    self.preview_role_overrides.insert(rk, rv);
                }
            }
            self.rebuild_role_remap_table();
        }
        if obj.contains_key("entities") {
            let mut next_table = if replace {
                vec![BrushworkEntityOverride::default(); self.entity_overrides.len()]
            } else {
                self.entity_overrides.clone()
            };
            for (idx, ov) in parsed_entities {
                next_table[idx] = ov;
            }
            let mut changed_indices: Vec<usize> = Vec::new();
            for idx in 0..self.entity_overrides.len() {
                if self.entity_overrides[idx] != next_table[idx] {
                    self.entity_overrides[idx] = next_table[idx];
                    changed_indices.push(idx);
                }
            }
            for idx in changed_indices {
                self.forget_entity_subtree_trails(idx);
            }
        }
        Ok(())
    }

    /// Atomically clears all live preview look, role & entity overrides, restoring exact authored
    /// parameters, durable role overrides, and placement overrides and resetting trails on
    /// affected entity subtrees.
    pub fn clear_preview_patch(&mut self) {
        self.apply_base_look(self.authored_look);
        self.preview_role_overrides.clear();
        self.rebuild_role_remap_table();
        let changed: Vec<usize> = self
            .entity_overrides
            .iter()
            .enumerate()
            .filter_map(|(i, ov)| ov.active.then_some(i))
            .collect();
        for ov in &mut self.entity_overrides {
            *ov = BrushworkEntityOverride::default();
        }
        for idx in changed {
            self.forget_entity_subtree_trails(idx);
        }
    }

    /// Forgets stroke trails for `root_idx` AND every descendant hold referencing it across scenes
    /// so dragging or resetting a parent never leaves stretched trails on nested children.
    fn forget_entity_subtree_trails(&mut self, root_idx: usize) {
        let mut queue = vec![root_idx];
        let mut seen = vec![false; self.entities.len()];
        if let Some(s) = seen.get_mut(root_idx) {
            *s = true;
        }
        while let Some(cur) = queue.pop() {
            self.forget_entity_trails(cur);
            for sc in &self.scenes {
                for h in &sc.holds {
                    if h.parent_entity_idx == Some(cur) {
                        if let Some(slot) = seen.get_mut(h.entity_idx) {
                            if !*slot {
                                *slot = true;
                                queue.push(h.entity_idx);
                            }
                        }
                    }
                }
            }
        }
    }

    /// Forgets the previous stroke places of every form of `entity_index` (slots are per entity).
    fn forget_entity_trails(&mut self, entity_index: usize) {
        let Some(ent) = self.entities.get(entity_index) else { return };
        for form in &ent.forms {
            if let Some(slot) = form.prev_slot_idx {
                self.prev_slots[slot].forget();
            }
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

    /// Sets the live scene-transition preview (`original`, `wind`, `swirl`, `loops`, `dissolve`,
    /// or one of the fluid winds `starry`, `vortices`, `tide`, `trade`, `gather`, `still`).
    /// `strength` is clamped to `0..=2`, `fade` to `0..=1`. An unknown mode or a non-finite
    /// number is refused (`false`) and changes nothing. A real change forgets every trail so no
    /// stale stretched ribbon is drawn from the old route. Allocation-free; a fluid wind's routes
    /// are baked here, once per mode and seed.
    ///
    /// `paperclip` instead hands every direct passage ([`Self::step_between`] and named
    /// `scene_id` navigation) to the book's authored styles (`Book.change` / `Scene.change`
    /// presets and per-hold `transition`s), with `strength` and `seed` scaling and seeding their
    /// routes; storyboard seeks keep the historic morph. Any other mode is an explicit preview that
    /// overrides the authored styles everywhere.
    pub fn set_transition(&mut self, mode: &str, strength: f64, fade: f64, seed: u32) -> bool {
        if mode == "paperclip" {
            let Some(next) = TransitionSettings::parse("original", strength, fade, seed) else {
                return false;
            };
            let tuned = self.passages.tune(next.strength, next.fade, seed);
            if tuned || self.choice != Choice::Authored || self.transition != TransitionSettings::default() {
                self.choice = Choice::Authored;
                self.transition = TransitionSettings::default();
                self.forget_all_trails();
            }
            return true;
        }
        let Some(next) = TransitionSettings::parse(mode, strength, fade, seed) else {
            return false;
        };
        let was_authored = self.choice == Choice::Authored;
        self.choice = Choice::Explicit;
        if next != self.transition || was_authored {
            self.transition = next;
            self.wind.bake(&next);
            self.forget_all_trails();
        }
        true
    }

    pub(super) fn forget_all_trails(&mut self) {
        for slot in &mut self.prev_slots {
            slot.forget();
        }
    }

    /// Seconds the direct passage `from` → `to` lasts under the authored styles: the destination's
    /// (else the book's) change preset `duration` (default 4), or longer when a hold's own
    /// `delay + duration` outlasts it. Indices past the last scene are clamped.
    pub fn transition_duration(&self, from: usize, to: usize) -> f64 {
        let last = self.scenes.len().saturating_sub(1);
        let (from, to) = (from.min(last), to.min(last));
        // The live route's seconds are cached when the route is entered.
        if self.route == Some((from, to)) {
            return f64::from(self.route_secs);
        }
        f64::from(self.passage_secs(from, to))
    }

}

/// Squared distance from `(px, py)` to the segment `(ax, ay) -> (bx, by)` (a point when they meet).
fn segment_distance_sq(px: f32, py: f32, ax: f32, ay: f32, bx: f32, by: f32) -> f32 {
    let (dx, dy) = (bx - ax, by - ay);
    let len_sq = dx * dx + dy * dy;
    let t = if len_sq > 0.0 {
        (((px - ax) * dx + (py - ay) * dy) / len_sq).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let (ex, ey) = (ax + dx * t - px, ay + dy * t - py);
    ex * ex + ey * ey
}

