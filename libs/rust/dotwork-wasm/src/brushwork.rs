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
}
