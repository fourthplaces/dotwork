//! Thin, panic-safe C-ABI bindings over `dotwork-designer-core` for native Apple (SwiftUI/Metal)
//! and future native desktop/mobile shells.

use dotwork_designer_core::{
    decide_escape, format_shortcut_label, search_quick_find, select_active_chat_controls,
    select_build_start_request, transition_edit_session, transition_exploration, transition_keymap,
    transition_selection, transition_tool, transition_workspace, validate_hit_fence,
    BuildStartRequestOptions, CanvasToolEvent, CanvasToolState, CommandBindingDescriptor,
    CommandEnv, EditSessionEvent, EditSessionState, EscapeContext, ExplorationUiEvent,
    ExplorationUiState, HitFence, KeymapTransitionEvent, QuickFindItem, SelectionContext,
    SelectionEvent, SelectionState, WorkspaceEvent, WorkspaceState,
};
use std::cell::RefCell;
use std::ffi::{c_char, CStr, CString};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::ptr;

thread_local! {
    static LAST_ERROR: RefCell<Option<CString>> = const { RefCell::new(None) };
}

fn clear_last_error() {
    LAST_ERROR.with(|slot| *slot.borrow_mut() = None);
}

fn set_last_error(msg: impl Into<String>) {
    let raw = msg.into().replace('\0', " ");
    let cstr = CString::new(raw).unwrap_or_else(|_| CString::new("FFI error").unwrap());
    LAST_ERROR.with(|slot| *slot.borrow_mut() = Some(cstr));
}

fn into_c_string(text: String) -> *mut c_char {
    match CString::new(text) {
        Ok(c) => c.into_raw(),
        Err(_) => {
            set_last_error("Result contained interior NUL byte.");
            ptr::null_mut()
        }
    }
}

fn panic_message(payload: Box<dyn std::any::Any + Send>) -> String {
    if let Some(s) = payload.downcast_ref::<&str>() {
        (*s).to_string()
    } else if let Some(s) = payload.downcast_ref::<String>() {
        s.clone()
    } else {
        "Rust panic in dotwork-designer-ffi".to_string()
    }
}

unsafe fn read_c_str<'a>(ptr: *const c_char, label: &str) -> Result<&'a str, String> {
    if ptr.is_null() {
        return Err(format!("Null {label} pointer."));
    }
    CStr::from_ptr(ptr)
        .to_str()
        .map_err(|e| format!("Invalid UTF-8 in {label}: {e}"))
}

#[no_mangle]
pub unsafe extern "C" fn dotwork_designer_last_error() -> *const c_char {
    LAST_ERROR.with(|slot| match slot.borrow().as_ref() {
        Some(cstr) => cstr.as_ptr(),
        None => ptr::null(),
    })
}

#[no_mangle]
pub unsafe extern "C" fn dotwork_designer_string_free(ptr: *mut c_char) {
    if !ptr.is_null() {
        let _ = catch_unwind(AssertUnwindSafe(|| {
            drop(CString::from_raw(ptr));
        }));
    }
}

#[no_mangle]
pub unsafe extern "C" fn dotwork_designer_transition_selection_json(
    state_json: *const c_char,
    event_json: *const c_char,
    ctx_json_or_null: *const c_char,
) -> *mut c_char {
    let res = catch_unwind(AssertUnwindSafe(|| {
        clear_last_error();
        let state_str = read_c_str(state_json, "state_json")?;
        let event_str = read_c_str(event_json, "event_json")?;
        let state: SelectionState =
            serde_json::from_str(state_str).map_err(|e| format!("state_json: {e}"))?;
        let event: SelectionEvent =
            serde_json::from_str(event_str).map_err(|e| format!("event_json: {e}"))?;
        let ctx: SelectionContext = if ctx_json_or_null.is_null() {
            SelectionContext::default()
        } else {
            let ctx_str = read_c_str(ctx_json_or_null, "ctx_json")?;
            if ctx_str.is_empty() {
                SelectionContext::default()
            } else {
                serde_json::from_str(ctx_str).map_err(|e| format!("ctx_json: {e}"))?
            }
        };
        let out = transition_selection(&state, event, &ctx);
        serde_json::to_string(&out).map_err(|e| format!("encode result: {e}"))
    }));
    match res {
        Ok(Ok(json)) => into_c_string(json),
        Ok(Err(msg)) => {
            set_last_error(msg);
            ptr::null_mut()
        }
        Err(payload) => {
            set_last_error(panic_message(payload));
            ptr::null_mut()
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn dotwork_designer_decide_escape_json(
    ctx_json: *const c_char,
) -> *mut c_char {
    let res = catch_unwind(AssertUnwindSafe(|| {
        clear_last_error();
        let ctx_str = read_c_str(ctx_json, "ctx_json")?;
        let ctx: EscapeContext =
            serde_json::from_str(ctx_str).map_err(|e| format!("ctx_json: {e}"))?;
        let decision = decide_escape(&ctx);
        serde_json::to_string(&decision).map_err(|e| format!("encode decision: {e}"))
    }));
    match res {
        Ok(Ok(json)) => into_c_string(json),
        Ok(Err(msg)) => {
            set_last_error(msg);
            ptr::null_mut()
        }
        Err(payload) => {
            set_last_error(panic_message(payload));
            ptr::null_mut()
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn dotwork_designer_transition_tool_json(
    state_json: *const c_char,
    event_json: *const c_char,
) -> *mut c_char {
    let res = catch_unwind(AssertUnwindSafe(|| {
        clear_last_error();
        let state_str = read_c_str(state_json, "state_json")?;
        let event_str = read_c_str(event_json, "event_json")?;
        let state: CanvasToolState =
            serde_json::from_str(state_str).map_err(|e| format!("state_json: {e}"))?;
        let event: CanvasToolEvent =
            serde_json::from_str(event_str).map_err(|e| format!("event_json: {e}"))?;
        let next = transition_tool(&state, event);
        serde_json::to_string(&next).map_err(|e| format!("encode tool state: {e}"))
    }));
    match res {
        Ok(Ok(json)) => into_c_string(json),
        Ok(Err(msg)) => {
            set_last_error(msg);
            ptr::null_mut()
        }
        Err(payload) => {
            set_last_error(panic_message(payload));
            ptr::null_mut()
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn dotwork_designer_validate_hit_fence_json(
    expected_json: *const c_char,
    incoming_json: *const c_char,
) -> i32 {
    let res = catch_unwind(AssertUnwindSafe(|| {
        clear_last_error();
        let exp_str = read_c_str(expected_json, "expected_json")?;
        let inc_str = read_c_str(incoming_json, "incoming_json")?;
        let expected: HitFence =
            serde_json::from_str(exp_str).map_err(|e| format!("expected_json: {e}"))?;
        let incoming: HitFence =
            serde_json::from_str(inc_str).map_err(|e| format!("incoming_json: {e}"))?;
        Ok::<bool, String>(validate_hit_fence(&expected, &incoming))
    }));
    match res {
        Ok(Ok(true)) => 1,
        Ok(Ok(false)) => 0,
        Ok(Err(msg)) => {
            set_last_error(msg);
            -1
        }
        Err(payload) => {
            set_last_error(panic_message(payload));
            -1
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn dotwork_designer_transition_edit_session_json(
    state_json: *const c_char,
    event_json: *const c_char,
) -> *mut c_char {
    let res = catch_unwind(AssertUnwindSafe(|| {
        clear_last_error();
        let state_str = read_c_str(state_json, "state_json")?;
        let event_str = read_c_str(event_json, "event_json")?;
        let state: EditSessionState =
            serde_json::from_str(state_str).map_err(|e| format!("state_json: {e}"))?;
        let event: EditSessionEvent =
            serde_json::from_str(event_str).map_err(|e| format!("event_json: {e}"))?;
        let out = transition_edit_session(&state, event);
        serde_json::to_string(&out).map_err(|e| format!("encode edit session: {e}"))
    }));
    match res {
        Ok(Ok(json)) => into_c_string(json),
        Ok(Err(msg)) => {
            set_last_error(msg);
            ptr::null_mut()
        }
        Err(payload) => {
            set_last_error(panic_message(payload));
            ptr::null_mut()
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn dotwork_designer_format_shortcut_label(
    shortcut: *const c_char,
    is_mac: i32,
    hold: i32,
) -> *mut c_char {
    let res = catch_unwind(AssertUnwindSafe(|| {
        clear_last_error();
        let spec = read_c_str(shortcut, "shortcut")?;
        Ok::<String, String>(format_shortcut_label(spec, is_mac != 0, hold != 0))
    }));
    match res {
        Ok(Ok(label)) => into_c_string(label),
        Ok(Err(msg)) => {
            set_last_error(msg);
            ptr::null_mut()
        }
        Err(payload) => {
            set_last_error(panic_message(payload));
            ptr::null_mut()
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn dotwork_designer_transition_keymap_json(
    active_holds_json: *const c_char,
    commands_json: *const c_char,
    env_json: *const c_char,
    event_json: *const c_char,
) -> *mut c_char {
    let res = catch_unwind(AssertUnwindSafe(|| {
        clear_last_error();
        let holds_str = read_c_str(active_holds_json, "active_holds_json")?;
        let cmds_str = read_c_str(commands_json, "commands_json")?;
        let env_str = read_c_str(env_json, "env_json")?;
        let ev_str = read_c_str(event_json, "event_json")?;
        let holds: Vec<String> =
            serde_json::from_str(holds_str).map_err(|e| format!("active_holds_json: {e}"))?;
        let commands: Vec<CommandBindingDescriptor> =
            serde_json::from_str(cmds_str).map_err(|e| format!("commands_json: {e}"))?;
        let env: CommandEnv =
            serde_json::from_str(env_str).map_err(|e| format!("env_json: {e}"))?;
        let ev: KeymapTransitionEvent =
            serde_json::from_str(ev_str).map_err(|e| format!("event_json: {e}"))?;
        let out = transition_keymap(&holds, &commands, &env, ev);
        serde_json::to_string(&out).map_err(|e| format!("encode keymap result: {e}"))
    }));
    match res {
        Ok(Ok(json)) => into_c_string(json),
        Ok(Err(msg)) => {
            set_last_error(msg);
            ptr::null_mut()
        }
        Err(payload) => {
            set_last_error(panic_message(payload));
            ptr::null_mut()
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn dotwork_designer_search_quick_find_json(
    items_json: *const c_char,
    raw_query: *const c_char,
) -> *mut c_char {
    let res = catch_unwind(AssertUnwindSafe(|| {
        clear_last_error();
        let items_str = read_c_str(items_json, "items_json")?;
        let query_str = read_c_str(raw_query, "raw_query")?;
        let items: Vec<QuickFindItem> =
            serde_json::from_str(items_str).map_err(|e| format!("items_json: {e}"))?;
        let hits = search_quick_find(&items, query_str);
        serde_json::to_string(&hits).map_err(|e| format!("encode quickfind hits: {e}"))
    }));
    match res {
        Ok(Ok(json)) => into_c_string(json),
        Ok(Err(msg)) => {
            set_last_error(msg);
            ptr::null_mut()
        }
        Err(payload) => {
            set_last_error(panic_message(payload));
            ptr::null_mut()
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn dotwork_designer_transition_exploration_json(
    state_json: *const c_char,
    event_json: *const c_char,
) -> *mut c_char {
    let res = catch_unwind(AssertUnwindSafe(|| {
        clear_last_error();
        let state_str = read_c_str(state_json, "state_json")?;
        let event_str = read_c_str(event_json, "event_json")?;
        let state: ExplorationUiState =
            serde_json::from_str(state_str).map_err(|e| format!("state_json: {e}"))?;
        let event: ExplorationUiEvent =
            serde_json::from_str(event_str).map_err(|e| format!("event_json: {e}"))?;
        let next = transition_exploration(&state, event);
        serde_json::to_string(&next).map_err(|e| format!("encode exploration state: {e}"))
    }));
    match res {
        Ok(Ok(json)) => into_c_string(json),
        Ok(Err(msg)) => {
            set_last_error(msg);
            ptr::null_mut()
        }
        Err(payload) => {
            set_last_error(panic_message(payload));
            ptr::null_mut()
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn dotwork_designer_select_exploration_controls_json(
    state_json: *const c_char,
) -> *mut c_char {
    let res = catch_unwind(AssertUnwindSafe(|| {
        clear_last_error();
        let state_str = read_c_str(state_json, "state_json")?;
        let state: ExplorationUiState =
            serde_json::from_str(state_str).map_err(|e| format!("state_json: {e}"))?;
        let partitioned = select_active_chat_controls(&state);
        serde_json::to_string(&partitioned)
            .map_err(|e| format!("encode exploration controls: {e}"))
    }));
    match res {
        Ok(Ok(json)) => into_c_string(json),
        Ok(Err(msg)) => {
            set_last_error(msg);
            ptr::null_mut()
        }
        Err(payload) => {
            set_last_error(panic_message(payload));
            ptr::null_mut()
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn dotwork_designer_build_exploration_start_request_json(
    state_json: *const c_char,
    options_json_or_null: *const c_char,
) -> *mut c_char {
    let res = catch_unwind(AssertUnwindSafe(|| {
        clear_last_error();
        let state_str = read_c_str(state_json, "state_json")?;
        let state: ExplorationUiState =
            serde_json::from_str(state_str).map_err(|e| format!("state_json: {e}"))?;
        let options: BuildStartRequestOptions = if options_json_or_null.is_null() {
            BuildStartRequestOptions::default()
        } else {
            let opt_str = read_c_str(options_json_or_null, "options_json")?;
            if opt_str.is_empty() {
                BuildStartRequestOptions::default()
            } else {
                serde_json::from_str(opt_str).map_err(|e| format!("options_json: {e}"))?
            }
        };
        let req = select_build_start_request(&state, &options);
        serde_json::to_string(&req).map_err(|e| format!("encode start request: {e}"))
    }));
    match res {
        Ok(Ok(json)) => into_c_string(json),
        Ok(Err(msg)) => {
            set_last_error(msg);
            ptr::null_mut()
        }
        Err(payload) => {
            set_last_error(panic_message(payload));
            ptr::null_mut()
        }
    }
}

/// Seam 2: pure workspace shell transition. An empty (but non-null) `state_json` uses
/// `WorkspaceState::default()`. Returns `WorkspaceTransitionResult` JSON.
#[no_mangle]
pub unsafe extern "C" fn dotwork_designer_transition_workspace_json(
    state_json: *const c_char,
    event_json: *const c_char,
) -> *mut c_char {
    let res = catch_unwind(AssertUnwindSafe(|| {
        clear_last_error();
        let state_str = read_c_str(state_json, "state_json")?;
        let event_str = read_c_str(event_json, "event_json")?;
        let state: WorkspaceState = if state_str.is_empty() {
            WorkspaceState::default()
        } else {
            serde_json::from_str(state_str).map_err(|e| format!("state_json: {e}"))?
        };
        let event: WorkspaceEvent =
            serde_json::from_str(event_str).map_err(|e| format!("event_json: {e}"))?;
        let out = transition_workspace(&state, event);
        serde_json::to_string(&out).map_err(|e| format!("encode workspace result: {e}"))
    }));
    match res {
        Ok(Ok(json)) => into_c_string(json),
        Ok(Err(msg)) => {
            set_last_error(msg);
            ptr::null_mut()
        }
        Err(payload) => {
            set_last_error(panic_message(payload));
            ptr::null_mut()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cabi_handles_nulls_malformed_json_and_last_error_safely() {
        unsafe {
            // Freeing null must be a safe no-op
            dotwork_designer_string_free(ptr::null_mut());

            // Null pointer returns null and populates last_error
            let out = dotwork_designer_decide_escape_json(ptr::null());
            assert!(out.is_null());
            let err_ptr = dotwork_designer_last_error();
            assert!(!err_ptr.is_null());
            assert!(CStr::from_ptr(err_ptr).to_str().unwrap().contains("Null"));

            // Malformed JSON returns null / -1 with clear error
            let bad = CString::new("{not-json").unwrap();
            let out2 = dotwork_designer_transition_selection_json(bad.as_ptr(), bad.as_ptr(), ptr::null());
            assert!(out2.is_null());
            let fence_rc = dotwork_designer_validate_hit_fence_json(bad.as_ptr(), bad.as_ptr());
            assert_eq!(fence_rc, -1);

            // Valid escape call clears last_error and returns alloc'd JSON
            let ok_ctx = CString::new(r#"{"activeGesture":true}"#).unwrap();
            let res_ptr = dotwork_designer_decide_escape_json(ok_ctx.as_ptr());
            assert!(!res_ptr.is_null());
            let res_str = CStr::from_ptr(res_ptr).to_str().unwrap();
            assert!(res_str.contains("cancelActiveGesture"));
            dotwork_designer_string_free(res_ptr);
            assert!(dotwork_designer_last_error().is_null());
        }
    }

    #[test]
    fn cabi_transition_workspace_defaults_empty_state_and_reports_errors() {
        unsafe {
            // Null event pointer -> null + last_error.
            let empty = CString::new("").unwrap();
            let out = dotwork_designer_transition_workspace_json(empty.as_ptr(), ptr::null());
            assert!(out.is_null());
            let err = CStr::from_ptr(dotwork_designer_last_error()).to_str().unwrap();
            assert!(err.contains("Null event_json"));

            // Unknown event type -> null + event_json error.
            let bad_ev = CString::new(r#"{"type":"nope"}"#).unwrap();
            let out = dotwork_designer_transition_workspace_json(empty.as_ptr(), bad_ev.as_ptr());
            assert!(out.is_null());
            let err = CStr::from_ptr(dotwork_designer_last_error()).to_str().unwrap();
            assert!(err.starts_with("event_json:"));

            // Empty state uses defaults; Mod+= zooms 0.65 -> 0.813 about the (0x0) viewport origin.
            let ev = CString::new(
                r#"{"type":"keyDown","event":{"key":"=","code":"Equal","metaKey":true}}"#,
            )
            .unwrap();
            let out = dotwork_designer_transition_workspace_json(empty.as_ptr(), ev.as_ptr());
            assert!(!out.is_null());
            let json: serde_json::Value =
                serde_json::from_str(CStr::from_ptr(out).to_str().unwrap()).unwrap();
            dotwork_designer_string_free(out);
            assert!(dotwork_designer_last_error().is_null());
            assert_eq!(json["state"]["stageZoom"], serde_json::json!(0.813));
            assert_eq!(json["keyHandled"], serde_json::json!(true));
            assert_eq!(json["changed"], serde_json::json!(true));
            assert_eq!(json["effects"], serde_json::json!([]));
        }
    }
}
