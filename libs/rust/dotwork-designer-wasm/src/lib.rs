//! Thin WASM bindings over `dotwork-designer-core` for Web Studio & embedded Web skins.
//! Strictly separate from `dotwork-wasm` (`pkg-player` < 1 MB consumer player).

use dotwork_designer_core::{
    decide_escape, format_shortcut_label, search_quick_find, select_active_chat_controls,
    select_build_start_request, transition_edit_session, transition_exploration, transition_keymap,
    transition_selection, transition_tool, transition_workspace, validate_hit_fence,
    BuildStartRequestOptions, CanvasToolEvent, CanvasToolState, CommandBindingDescriptor,
    CommandEnv, EditSessionEvent, EditSessionState, EscapeContext, ExplorationUiEvent,
    ExplorationUiState, HitFence, KeymapTransitionEvent, QuickFindItem, SelectionContext,
    SelectionEvent, SelectionState, WorkspaceEvent, WorkspaceState,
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

#[wasm_bindgen(js_name = transitionEditSessionJson)]
pub fn transition_edit_session_json(
    state_json: &str,
    event_json: &str,
) -> Result<String, JsValue> {
    let state: EditSessionState = serde_json::from_str(state_json).map_err(to_js_err)?;
    let event: EditSessionEvent = serde_json::from_str(event_json).map_err(to_js_err)?;
    let res = transition_edit_session(&state, event);
    serde_json::to_string(&res).map_err(to_js_err)
}

#[wasm_bindgen(js_name = formatShortcutLabel)]
pub fn format_shortcut_label_wasm(shortcut: &str, is_mac: bool, hold: bool) -> String {
    format_shortcut_label(shortcut, is_mac, hold)
}

#[wasm_bindgen(js_name = transitionKeymapJson)]
pub fn transition_keymap_json(
    active_holds_json: &str,
    commands_json: &str,
    env_json: &str,
    event_json: &str,
) -> Result<String, JsValue> {
    let holds: Vec<String> = serde_json::from_str(active_holds_json).map_err(to_js_err)?;
    let commands: Vec<CommandBindingDescriptor> =
        serde_json::from_str(commands_json).map_err(to_js_err)?;
    let env: CommandEnv = serde_json::from_str(env_json).map_err(to_js_err)?;
    let ev: KeymapTransitionEvent = serde_json::from_str(event_json).map_err(to_js_err)?;
    let res = transition_keymap(&holds, &commands, &env, ev);
    serde_json::to_string(&res).map_err(to_js_err)
}

#[wasm_bindgen(js_name = searchQuickFindJson)]
pub fn search_quick_find_json(items_json: &str, raw_query: &str) -> Result<String, JsValue> {
    let items: Vec<QuickFindItem> = serde_json::from_str(items_json).map_err(to_js_err)?;
    let hits = search_quick_find(&items, raw_query);
    serde_json::to_string(&hits).map_err(to_js_err)
}

#[wasm_bindgen(js_name = transitionExplorationJson)]
pub fn transition_exploration_json(
    state_json: &str,
    event_json: &str,
) -> Result<String, JsValue> {
    let state: ExplorationUiState = serde_json::from_str(state_json).map_err(to_js_err)?;
    let event: ExplorationUiEvent = serde_json::from_str(event_json).map_err(to_js_err)?;
    let next = transition_exploration(&state, event);
    serde_json::to_string(&next).map_err(to_js_err)
}

#[wasm_bindgen(js_name = selectExplorationControlsJson)]
pub fn select_exploration_controls_json(state_json: &str) -> Result<String, JsValue> {
    let state: ExplorationUiState = serde_json::from_str(state_json).map_err(to_js_err)?;
    let partitioned = select_active_chat_controls(&state);
    serde_json::to_string(&partitioned).map_err(to_js_err)
}

#[wasm_bindgen(js_name = buildExplorationStartRequestJson)]
pub fn build_exploration_start_request_json(
    state_json: &str,
    options_json: &str,
) -> Result<String, JsValue> {
    let state: ExplorationUiState = serde_json::from_str(state_json).map_err(to_js_err)?;
    let options: BuildStartRequestOptions = if options_json.is_empty() {
        BuildStartRequestOptions::default()
    } else {
        serde_json::from_str(options_json).map_err(to_js_err)?
    };
    let req = select_build_start_request(&state, &options);
    serde_json::to_string(&req).map_err(to_js_err)
}

/// Seam 2: pure workspace shell transition. An empty `state_json` uses `WorkspaceState::default()`.
/// Returns `WorkspaceTransitionResult` JSON (`{ state, effects, changed, keyHandled }`).
#[wasm_bindgen(js_name = transitionWorkspaceJson)]
pub fn transition_workspace_json(state_json: &str, event_json: &str) -> Result<String, JsValue> {
    let state: WorkspaceState = if state_json.is_empty() {
        WorkspaceState::default()
    } else {
        serde_json::from_str(state_json).map_err(to_js_err)?
    };
    let event: WorkspaceEvent = serde_json::from_str(event_json).map_err(to_js_err)?;
    let res = transition_workspace(&state, event);
    serde_json::to_string(&res).map_err(to_js_err)
}
