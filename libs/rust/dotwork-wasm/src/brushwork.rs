//! Thin `wasm-bindgen` wrapper over the single-source [`dotwork_runtime::brushwork::BrushworkEngine`].
//!
//! Exposes the exact same Rust brushstroke choreography engine used by Apple Metal and Android
//! directly to WebGPU / WebGL2 hosts with zero duplicated simulation logic.

use dotwork_runtime::brushwork::BrushworkEngine;
use wasm_bindgen::prelude::*;

use crate::js_error;

#[wasm_bindgen]
pub struct WasmBrushworkEngine {
    inner: BrushworkEngine,
}

#[wasm_bindgen]
impl WasmBrushworkEngine {
    #[wasm_bindgen(constructor)]
    pub fn new(book_json: &str, max_instances: usize) -> Result<WasmBrushworkEngine, JsError> {
        let inner = BrushworkEngine::from_book_json_bytes(book_json.as_bytes(), max_instances)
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

    #[wasm_bindgen(js_name = totalDots)]
    pub fn total_dots(&self) -> usize {
        self.inner.total_painting_dots()
    }

    #[wasm_bindgen(js_name = setPointer)]
    pub fn set_pointer(&mut self, x_norm: f64, y_norm: f64, active: bool, down: bool) {
        self.inner.set_pointer(x_norm, y_norm, active, down);
    }

    #[wasm_bindgen]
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

    /// One frame straight from scene index `from` to `to` at directed `progress` (0..1), never
    /// through the scenes between. Authored Paperclip styles drive it unless an explicit
    /// `setTransition` preview is set. Returns the instance count.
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

    /// Seconds the authored direct passage `from` → `to` lasts (preset duration, default 4, or a
    /// longer hold's own timing).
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

    #[wasm_bindgen(js_name = instanceBytes)]
    pub fn instance_bytes(&self) -> Vec<u8> {
        self.inner.instance_bytes().to_vec()
    }

    #[wasm_bindgen(js_name = paramsF32)]
    pub fn params_f32(&self) -> Vec<f32> {
        self.inner.params_f32().to_vec()
    }

    /// Live scene-transition preview: `mode` is `original`, `wind`, `swirl`, `loops`,
    /// `dissolve`, or one of the fluid winds `starry`, `vortices`, `tide`, `trade`, `gather`,
    /// `still`; `strength` 0..2, `fade` 0..1, `seed` u32. Returns `false` (and keeps the
    /// current settings) for an unknown mode or a non-finite number. `paperclip` hands direct
    /// passages back to the book's authored styles.
    #[wasm_bindgen(js_name = setTransition)]
    pub fn set_transition(&mut self, mode: &str, strength: f64, fade: f64, seed: u32) -> bool {
        self.inner.set_transition(mode, strength, fade, seed)
    }
}

// A separate `impl` so that `cfg` removes the whole block before `wasm-bindgen` expands it.
#[cfg(feature = "stroke-motion")]
#[wasm_bindgen]
impl WasmBrushworkEngine {
    #[wasm_bindgen(js_name = setStrokeControls)]
    pub fn set_stroke_controls(&mut self, life: f32, length: f32, size: f32) {
        self.inner.set_stroke_controls(life, length, size);
    }

    /// Throws an `Error` with the engine's message when the pose is refused.
    #[wasm_bindgen(js_name = setStrokePose)]
    pub fn set_stroke_pose(&mut self, painting: &str, rows: &[f32]) -> Result<(), JsError> {
        self.inner
            .set_stroke_pose(painting, rows)
            .map_err(js_error)
    }

    /// Address of the latest instance bytes in WASM linear memory, to read them without the copy
    /// `instanceBytes` makes. Their length is 32 bytes times the count the latest `step` returned.
    ///
    /// Read only, and only for a short time: the address and any view over it are invalid after the
    /// next `step`, `setStrokeControls`, `setStrokePose` or `free` on this engine, and any WASM
    /// memory growth (by any object) detaches existing JS views. Build the view from
    /// `WasmDotworkPlayer.memory().buffer` right before use and do not keep it across calls or an
    /// `await`.
    #[wasm_bindgen(js_name = instancePtr)]
    pub fn instance_ptr(&self) -> usize {
        self.inner.instance_bytes().as_ptr() as usize
    }

    /// Stable id of the entity whose visible stroke is under viewport pixel `(x, y)` in the latest
    /// frame (topmost first; gaps and hidden strokes fall through to lower layers), or `undefined`.
    /// `tolerance` is in pixels, clamped to 0..32.
    #[wasm_bindgen(js_name = pickEntity)]
    pub fn pick_entity(&self, x: f64, y: f64, tolerance: f64) -> Option<String> {
        let idx = self.inner.pick_entity(x as f32, y as f32, tolerance as f32)?;
        self.inner.entity_id(idx).map(str::to_owned)
    }

    /// Latest-frame viewport-pixel bounds of every entity, in entity order:
    /// `[{ id, visible, minX, minY, maxX, maxY, depth }]`.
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
                })
            })
            .collect();
        serde_json::Value::Array(arr).to_string()
    }

    /// Reversible preview override of entity `id`: `scale` and `alpha` multiply its hold, `dx`/`dy`
    /// add to its place in page units (as hold `at`). `false` when no entity has that id.
    #[wasm_bindgen(js_name = setEntityOverride)]
    pub fn set_entity_override(&mut self, id: &str, scale: f32, alpha: f32, dx: f32, dy: f32) -> bool {
        self.inner.set_entity_override_by_id(id, scale, alpha, dx, dy)
    }

    /// Live preview of a swirl's speed and dab width (scene index, hold key, original `arrows`
    /// index, engine moment). `false`, changing nothing, when refused.
    #[wasm_bindgen(js_name = setSwirl)]
    pub fn set_swirl(&mut self, scene: u32, id: &str, arrow_index: u32, speed: f64, width: f64, time: f64) -> bool {
        self.inner.set_swirl(scene as usize, id, arrow_index as usize, speed, width, time)
    }

    /// Cancels every preview override; the next `step` draws the authored book again.
    #[wasm_bindgen(js_name = clearAllEntityOverrides)]
    pub fn clear_all_entity_overrides(&mut self) {
        self.inner.clear_all_entity_overrides();
    }
}
