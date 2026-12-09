//! `dotwork-wasm`: lean consumer player WASM (`libs/render-host/wasm/pkg-player`) exposing
//! [`WasmDotworkPlayer`] over pure `dotwork-runtime` (`default-features = false`).

mod artwork;
mod brushwork;

pub use artwork::WasmDotworkPlayer;
pub use brushwork::WasmBrushworkEngine;

/// A refusal as the JS exception wasm-bindgen throws (`Error` with this message).
pub(crate) fn js_error(message: String) -> wasm_bindgen::JsError {
    wasm_bindgen::JsError::new(&message)
}
