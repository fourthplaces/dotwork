//! Dedicated `wasm-bindgen` wrapper over [`dotwork_brushwork::BrushworkEngine`]
//! (`libs/particle-host/wasm/pkg-brushwork`).
//!
//! Kept strictly separate from lean `dotwork-wasm` (`pkg-player`, < 1 MB) so shader-only players
//! never pay for Brushwork, while Brushwork web players and Studio get the full Rust simulation,
//! `.dwpt` v1 binary painting decoding, zero-copy linear memory pointers, and exact picking.

use std::collections::HashMap;

use dotwork_brushwork::brushwork::{
    BrushworkEngine, BRUSHWORK_INSTANCE_STRIDE_BYTES, BRUSHWORK_PARAMS_F32_COUNT,
};
use wasm_bindgen::prelude::*;

fn js_error(message: String) -> JsError {
    JsError::new(&message)
}

#[wasm_bindgen]
pub struct WasmBrushworkEngine {
    inner: BrushworkEngine,
}

#[wasm_bindgen]
impl WasmBrushworkEngine {
    /// Exposes this WASM module's linear `WebAssembly.Memory` for zero-copy typed-array views
    /// at `instancePtr()` and `paramsPtr()`.
    #[wasm_bindgen(js_name = memory)]
    pub fn memory() -> JsValue {
        wasm_bindgen::memory()
    }

    /// Per-instance byte stride emitted by `step` / `stepBetween`.
    #[wasm_bindgen(js_name = instanceStrideBytes)]
    pub fn instance_stride_bytes() -> usize {
        BRUSHWORK_INSTANCE_STRIDE_BYTES
    }

    /// Number of `f32` values in the `BrushworkParams` uniform block.
    #[wasm_bindgen(js_name = paramsF32Count)]
    pub fn params_f32_count() -> usize {
        BRUSHWORK_PARAMS_F32_COUNT
    }

    /// Returns canonical `dotwork_brushwork::native_gaps` JSON array for a `BookDocument` JSON
    /// string and packed binary `.dwpt` v1 assets (exact same single-source check used at export,
    /// decoding real DWPT headers/parts so WASM and export gap reports always agree 100%).
    #[wasm_bindgen(js_name = nativeGapsWithAssetsJson)]
    pub fn native_gaps_with_assets_json(
        book_json: &str,
        asset_keys: Vec<String>,
        asset_bytes: &[u8],
        asset_offsets: &[u32],
        asset_lengths: &[u32],
    ) -> Result<String, JsError> {
        if asset_keys.len() != asset_offsets.len() || asset_keys.len() != asset_lengths.len() {
            return Err(js_error(
                "asset_keys, asset_offsets, and asset_lengths must have identical lengths."
                    .to_string(),
            ));
        }
        let book: serde_json::Value =
            serde_json::from_str(book_json).map_err(|e| js_error(format!("Invalid book JSON: {e}")))?;
        let mut table: HashMap<&str, &[u8]> = HashMap::with_capacity(asset_keys.len());
        for i in 0..asset_keys.len() {
            let start = asset_offsets[i] as usize;
            let len = asset_lengths[i] as usize;
            let end = start
                .checked_add(len)
                .ok_or_else(|| js_error("DWPT asset slice offset overflow.".to_string()))?;
            let slice = asset_bytes
                .get(start..end)
                .ok_or_else(|| js_error(format!("DWPT asset `{}` slice out of bounds.", asset_keys[i])))?;
            table.insert(asset_keys[i].as_str(), slice);
        }
        let gaps = dotwork_brushwork::native_gaps(&book, |key| table.get(key).copied());
        serde_json::to_string(&gaps).map_err(|e| js_error(format!("Serialize native_gaps: {e}")))
    }

    /// Returns canonical `dotwork_brushwork::native_gaps` JSON array for a `BookDocument` JSON
    /// string with no external `.dwpt` binary assets.
    #[wasm_bindgen(js_name = nativeGapsJson)]
    pub fn native_gaps_json(book_json: &str) -> Result<String, JsError> {
        let book: serde_json::Value =
            serde_json::from_str(book_json).map_err(|e| js_error(format!("Invalid book JSON: {e}")))?;
        let gaps = dotwork_brushwork::native_gaps(&book, |_| None);
        serde_json::to_string(&gaps).map_err(|e| js_error(format!("Serialize native_gaps: {e}")))
    }

    #[wasm_bindgen(constructor)]
    pub fn new(book_json: &str, max_instances: usize) -> Result<WasmBrushworkEngine, JsError> {
        let inner = BrushworkEngine::from_book_json_bytes(book_json.as_bytes(), max_instances)
            .map_err(js_error)?;
        Ok(Self { inner })
    }

    /// Constructs a `WasmBrushworkEngine` from a `skin.book` JSON string plus packed binary
    /// `.dwpt` v1 assets (`asset_keys[i]` occupies `asset_bytes[asset_offsets[i] .. +asset_lengths[i]]`).
    #[wasm_bindgen(js_name = fromBookWithAssets)]
    pub fn from_book_with_assets(
        book_json: &str,
        asset_keys: Vec<String>,
        asset_bytes: &[u8],
        asset_offsets: &[u32],
        asset_lengths: &[u32],
        max_instances: usize,
    ) -> Result<WasmBrushworkEngine, JsError> {
        if asset_keys.len() != asset_offsets.len() || asset_keys.len() != asset_lengths.len() {
            return Err(js_error(
                "asset_keys, asset_offsets, and asset_lengths must have identical lengths."
                    .to_string(),
            ));
        }
        let mut table: HashMap<&str, &[u8]> = HashMap::with_capacity(asset_keys.len());
        for i in 0..asset_keys.len() {
            let start = asset_offsets[i] as usize;
            let len = asset_lengths[i] as usize;
            let end = start
                .checked_add(len)
                .ok_or_else(|| js_error("DWPT asset slice offset overflow.".to_string()))?;
            let slice = asset_bytes
                .get(start..end)
                .ok_or_else(|| js_error(format!("DWPT asset `{}` slice out of bounds.", asset_keys[i])))?;
            table.insert(asset_keys[i].as_str(), slice);
        }
        let inner = BrushworkEngine::from_book_json_bytes_with_assets(
            book_json.as_bytes(),
            |key| table.get(key).copied(),
            max_instances,
        )
        .map_err(js_error)?;
        Ok(Self { inner })
    }

    #[wasm_bindgen(js_name = sceneNamesJson)]
    pub fn scene_names_json(&self) -> String {
        let arr: Vec<serde_json::Value> = self
            .inner
            .scene_names()
            .into_iter()
            .map(|s| serde_json::Value::String(s.to_owned()))
            .collect();
        serde_json::Value::Array(arr).to_string()
    }

    #[wasm_bindgen(js_name = entityIdsJson)]
    pub fn entity_ids_json(&self) -> String {
        let arr: Vec<serde_json::Value> = self
            .inner
            .entity_ids()
            .into_iter()
            .map(|s| serde_json::Value::String(s.to_owned()))
            .collect();
        serde_json::Value::Array(arr).to_string()
    }

    #[wasm_bindgen(js_name = totalDots)]
    pub fn total_dots(&self) -> usize {
        self.inner.total_painting_dots()
    }

    #[wasm_bindgen(js_name = setPointer)]
    pub fn set_pointer(&mut self, x_norm: f64, y_norm: f64, active: bool, down: bool) {
        self.inner.set_pointer(x_norm, y_norm, active, down);
    }

    #[wasm_bindgen]
    #[allow(clippy::too_many_arguments)]
    pub fn step(
        &mut self,
        time_secs: f64,
        dt_secs: f64,
        width_px: f64,
        height_px: f64,
        scene_id: Option<String>,
        storyboard: Option<f64>,
        calm: bool,
    ) -> usize {
        self.inner
            .step(
                time_secs,
                dt_secs,
                width_px,
                height_px,
                scene_id.as_deref(),
                storyboard,
                calm,
            )
            .instance_count
    }

    #[wasm_bindgen(js_name = stepBetween)]
    #[allow(clippy::too_many_arguments)]
    pub fn step_between(
        &mut self,
        time_secs: f64,
        dt_secs: f64,
        width_px: f64,
        height_px: f64,
        from: usize,
        to: usize,
        progress: f64,
        calm: bool,
    ) -> usize {
        self.inner
            .step_between(time_secs, dt_secs, width_px, height_px, from, to, progress, calm)
            .instance_count
    }

    #[wasm_bindgen(js_name = transitionDuration)]
    pub fn transition_duration(&self, from: usize, to: usize) -> f64 {
        self.inner.transition_duration(from, to)
    }

    #[wasm_bindgen(js_name = activeSceneIndex)]
    pub fn active_scene_index(&self) -> usize {
        self.inner.active_scene_index()
    }

    #[wasm_bindgen(js_name = activeSceneName)]
    pub fn active_scene_name(&self) -> String {
        self.inner.active_scene_name().to_string()
    }

    #[wasm_bindgen(js_name = instancePtr)]
    pub fn instance_ptr(&self) -> usize {
        self.inner.instance_bytes().as_ptr() as usize
    }

    #[wasm_bindgen(js_name = instanceByteLen)]
    pub fn instance_byte_len(&self) -> usize {
        self.inner.instance_bytes().len()
    }

    #[wasm_bindgen(js_name = instanceBytes)]
    pub fn instance_bytes(&self) -> Vec<u8> {
        self.inner.instance_bytes().to_vec()
    }

    #[wasm_bindgen(js_name = paramsPtr)]
    pub fn params_ptr(&self) -> usize {
        self.inner.params_f32().as_ptr() as usize
    }

    #[wasm_bindgen(js_name = paramsF32)]
    pub fn params_f32(&self) -> Vec<f32> {
        self.inner.params_f32().to_vec()
    }

    #[wasm_bindgen(js_name = setTransition)]
    pub fn set_transition(&mut self, mode: &str, strength: f64, fade: f64, seed: u32) -> bool {
        self.inner.set_transition(mode, strength, fade, seed)
    }

    #[wasm_bindgen(js_name = setStrokeControls)]
    pub fn set_stroke_controls(&mut self, life: f32, length: f32, size: f32) {
        self.inner.set_stroke_controls(life, length, size);
    }

    #[wasm_bindgen(js_name = setStrokePose)]
    pub fn set_stroke_pose(&mut self, painting: &str, rows: &[f32]) -> Result<(), JsError> {
        self.inner
            .set_stroke_pose(painting, rows)
            .map_err(js_error)
    }

    #[wasm_bindgen(js_name = pickEntity)]
    pub fn pick_entity(&self, x: f64, y: f64, tolerance: f64) -> Option<String> {
        let idx = self.inner.pick_entity(x as f32, y as f32, tolerance as f32)?;
        self.inner.entity_id(idx).map(str::to_owned)
    }

    #[wasm_bindgen(js_name = entityBoundsJson)]
    pub fn entity_bounds_json(&self) -> String {
        let arr: Vec<serde_json::Value> = self
            .inner
            .entity_bounds()
            .iter()
            .map(|b| {
                serde_json::json!({
                    "id": self.inner.entity_id(b.entity_index as usize).unwrap_or(""),
                    "visible": b.visible != 0,
                    "minX": b.min_x,
                    "minY": b.min_y,
                    "maxX": b.max_x,
                    "maxY": b.max_y,
                    "depth": b.depth,
                    "presence": b.presence,
                })
            })
            .collect();
        serde_json::Value::Array(arr).to_string()
    }

    /// Latest-frame draw-order instance ranges (`[{ id, entityIndex, first, count, depth }]`)
    /// for depth-interleaved rendering with backplates.
    #[wasm_bindgen(js_name = entityRangesJson)]
    pub fn entity_ranges_json(&self) -> String {
        let bounds = self.inner.entity_bounds();
        let arr: Vec<serde_json::Value> = self
            .inner
            .entity_ranges()
            .iter()
            .map(|r| {
                let idx = r.entity_index as usize;
                let depth = bounds.get(idx).map(|b| b.depth).unwrap_or(0.0);
                serde_json::json!({
                    "id": self.inner.entity_id(idx).unwrap_or(""),
                    "entityIndex": r.entity_index,
                    "first": r.first,
                    "count": r.count,
                    "depth": depth,
                })
            })
            .collect();
        serde_json::Value::Array(arr).to_string()
    }

    #[wasm_bindgen(js_name = setEntityOverride)]
    pub fn set_entity_override(&mut self, id: &str, scale: f32, alpha: f32, dx: f32, dy: f32) -> bool {
        self.inner.set_entity_override_by_id(id, scale, alpha, dx, dy)
    }

    #[wasm_bindgen(js_name = clearEntityOverride)]
    pub fn clear_entity_override(&mut self, id: &str) -> bool {
        if let Some(idx) = self.inner.entity_index_of(id) {
            self.inner.clear_entity_override(idx)
        } else {
            false
        }
    }

    #[wasm_bindgen(js_name = clearAllEntityOverrides)]
    pub fn clear_all_entity_overrides(&mut self) {
        self.inner.clear_all_entity_overrides();
    }

    /// Installs or clears a durable runtime theme role colour override (`hex: undefined` clears).
    #[wasm_bindgen(js_name = setRoleOverride)]
    pub fn set_role_override(&mut self, role: &str, hex: Option<String>) -> Result<(), JsError> {
        self.inner
            .set_role_override(role, hex.as_deref())
            .map_err(js_error)
    }

    /// Clears all durable runtime theme role colour overrides.
    #[wasm_bindgen(js_name = clearRoleOverrides)]
    pub fn clear_role_overrides(&mut self) {
        self.inner.clear_role_overrides();
    }

    /// Transactionally applies a live preview patch (entity placement/visibility/brush/dots +
    /// concrete surface look knobs + theme role colour remaps) without rebuilding the engine.
    #[wasm_bindgen(js_name = applyPreviewPatchJson)]
    pub fn apply_preview_patch_json(&mut self, patch_json: &str) -> Result<(), JsError> {
        let patch: serde_json::Value = serde_json::from_str(patch_json)
            .map_err(|e| js_error(format!("Invalid preview patch JSON: {e}")))?;
        self.inner.apply_preview_patch(&patch).map_err(js_error)
    }

    /// Atomically restores authored `.pc` look & entity placements, clearing all live preview overrides.
    #[wasm_bindgen(js_name = clearPreviewPatch)]
    pub fn clear_preview_patch(&mut self) {
        self.inner.clear_preview_patch();
    }

    #[wasm_bindgen(js_name = setSwirl)]
    pub fn set_swirl(
        &mut self,
        scene: u32,
        id: &str,
        arrow_index: u32,
        speed: f64,
        width: f64,
        time: f64,
    ) -> bool {
        self.inner
            .set_swirl(scene as usize, id, arrow_index as usize, speed, width, time)
    }
}
