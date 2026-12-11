//! Thin WASM bindings over `dotwork-designer-core` for Web Studio & embedded Web skins.
//! Strictly separate from `dotwork-wasm` (`pkg-player` < 1 MB consumer player).

use dotwork_designer_core::{
    decide_escape, transition_selection, transition_tool, validate_hit_fence, CanvasToolEvent,
    CanvasToolState, EscapeContext, HitFence, SelectionContext, SelectionEvent, SelectionState,
};
use wasm_bindgen::prelude::*;

fn to_js_err(err: impl std::fmt::Display) -> JsValue {
    JsValue::from_str(&err.to_string())
}

#[wasm_bindgen(js_name = transitionSelectionJson)]
pub fn transition_selection_json(
    state_json: &str,
    event_json: &str,
    ctx_json: &str,
) -> Result<String, JsValue> {
    let state: SelectionState = serde_json::from_str(state_json).map_err(to_js_err)?;
    let event: SelectionEvent = serde_json::from_str(event_json).map_err(to_js_err)?;
    let ctx: SelectionContext = if ctx_json.is_empty() {
        SelectionContext::default()
    } else {
        serde_json::from_str(ctx_json).map_err(to_js_err)?
    };
    let result = transition_selection(&state, event, &ctx);
    serde_json::to_string(&result).map_err(to_js_err)
}

#[wasm_bindgen(js_name = decideEscapeJson)]
pub fn decide_escape_json(ctx_json: &str) -> Result<String, JsValue> {
    let ctx: EscapeContext = serde_json::from_str(ctx_json).map_err(to_js_err)?;
    let decision = decide_escape(&ctx);
    serde_json::to_string(&decision).map_err(to_js_err)
}

#[wasm_bindgen(js_name = transitionToolJson)]
pub fn transition_tool_json(state_json: &str, event_json: &str) -> Result<String, JsValue> {
    let state: CanvasToolState = serde_json::from_str(state_json).map_err(to_js_err)?;
    let event: CanvasToolEvent = serde_json::from_str(event_json).map_err(to_js_err)?;
    let next = transition_tool(&state, event);
    serde_json::to_string(&next).map_err(to_js_err)
}

#[wasm_bindgen(js_name = validateHitFenceJson)]
pub fn validate_hit_fence_json(expected_json: &str, incoming_json: &str) -> Result<bool, JsValue> {
    let expected: HitFence = serde_json::from_str(expected_json).map_err(to_js_err)?;
    let incoming: HitFence = serde_json::from_str(incoming_json).map_err(to_js_err)?;
    Ok(validate_hit_fence(&expected, &incoming))
}
