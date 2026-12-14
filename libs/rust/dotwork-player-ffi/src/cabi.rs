//! Thin C ABI over [`crate::Player`] for native Apple (`DotworkPlayerFFI.xcframework`) and
//! Android JNI hosts.
//!
//! Every `extern "C"` entry point validates null pointers and wraps its body in
//! `std::panic::catch_unwind`, storing error details in a thread-local buffer read with
//! [`dotwork_player_last_error`]. On the hot path ([`dotwork_player_eval_frame_into`]), a valid
//! call writes directly into the caller-owned uniform arena with zero heap allocations.

#![allow(clippy::missing_safety_doc)]

use std::cell::RefCell;
use std::ffi::{c_char, CStr, CString};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::ptr;
use std::slice;

use dotwork_runtime::eval::{InputSource, OnResize, PassColorSpace, PassFormat, PassSpec, RollMode, SceneTransitionRequest};
use dotwork_runtime::schema::DotworkBundle;
use serde_json::{json, Map, Value};

use crate::{CueSource, Player, PlayerEvent, PlayerOptions, NATIVE_CAPABILITIES};

/// Opaque handle owning one [`Player`] on the Rust heap.
pub struct DotworkPlayerHandle {
    player: Player,
}

/// Per-pass frame flags written by [`dotwork_player_eval_frame_into`].
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DotworkPassFrameFlags {
    pub params_changed: u8,
    pub feedback_clear: u8,
    pub feedback_warmup_frames: u8,
    pub feedback_resample: u8,
    pub width_px: u32,
    pub height_px: u32,
}

thread_local! {
    static LAST_ERROR: RefCell<CString> = RefCell::new(CString::new("").unwrap_or_default());
}

static EMPTY_CSTR: &[u8] = b"\0";

fn set_last_error(message: impl AsRef<str>) {
    let clean = message.as_ref().replace('\0', " ");
    let cstr = CString::new(clean).unwrap_or_else(|_| CString::new("invalid error string").unwrap());
    let _ = LAST_ERROR.try_with(|slot| {
        if let Ok(mut guard) = slot.try_borrow_mut() {
            *guard = cstr;
        }
    });
}

fn clear_last_error() {
    let _ = LAST_ERROR.try_with(|slot| {
        if let Ok(mut guard) = slot.try_borrow_mut() {
            if !guard.as_bytes().is_empty() {
                *guard = CString::new("").unwrap_or_default();
            }
        }
    });
}

fn into_c_string(text: String) -> *mut c_char {
    let clean = text.replace('\0', " ");
    match CString::new(clean) {
        Ok(s) => s.into_raw(),
        Err(_) => {
            set_last_error("Failed to encode C string.");
            ptr::null_mut()
        }
    }
}

unsafe fn read_c_str<'a>(ptr: *const c_char, name: &str) -> Result<&'a str, String> {
    if ptr.is_null() {
        return Err(format!("Null pointer passed for {name}."));
    }
    CStr::from_ptr(ptr)
        .to_str()
        .map_err(|_| format!("{name} is not valid UTF-8."))
}

unsafe fn read_optional_c_str<'a>(ptr: *const c_char, name: &str) -> Result<Option<&'a str>, String> {
    if ptr.is_null() {
        return Ok(None);
    }
    read_c_str(ptr, name).map(Some)
}

fn panic_message(payload: Box<dyn std::any::Any + Send>) -> String {
    if let Some(s) = payload.downcast_ref::<&str>() {
        format!("internal panic: {s}")
    } else if let Some(s) = payload.downcast_ref::<String>() {
        format!("internal panic: {s}")
    } else {
        "internal panic".to_string()
    }
}

fn parse_options(text: Option<&str>) -> Result<PlayerOptions, String> {
    let Some(raw) = text.filter(|s| !s.trim().is_empty()) else {
        return Ok(PlayerOptions::default());
    };
    let value: Value = serde_json::from_str(raw).map_err(|e| format!("Invalid options JSON: {e}"))?;
    let Some(obj) = value.as_object() else {
        return Err("Options JSON must be an object.".to_string());
    };
    let mut opts = PlayerOptions::default();
    if let Some(allow) = obj.get("allowOutsideSweet").and_then(Value::as_bool) {
        opts.sweet_guard = !allow;
    } else if let Some(guard) = obj.get("sweetGuard").and_then(Value::as_bool) {
        opts.sweet_guard = guard;
    }
    if let Some(scale) = obj.get("maxScale").and_then(Value::as_f64) {
        if scale > 0.0 && scale.is_finite() {
            opts.max_scale = scale;
        }
    }
    if let Some(hist) = obj.get("historySecs") {
        if hist.is_null() {
            opts.history_secs = None;
        } else if let Some(secs) = hist.as_f64() {
            opts.history_secs = Some(secs.max(0.0));
        }
    }
    Ok(opts)
}

fn format_str(fmt: PassFormat) -> &'static str {
    match fmt {
        PassFormat::Rgba8Unorm => "rgba8_unorm",
        PassFormat::Rgba16Float => "rgba16_float",
    }
}

fn color_space_str(cs: PassColorSpace) -> &'static str {
    match cs {
        PassColorSpace::Srgb => "srgb",
        PassColorSpace::Linear => "linear",
    }
}

fn on_resize_str(r: OnResize) -> &'static str {
    match r {
        OnResize::Clear => "clear",
        OnResize::Resample => "resample",
    }
}

fn pass_to_json(
    player: &Player,
    spec: &PassSpec,
    frame_range: Option<std::ops::Range<usize>>,
    params_range: Option<std::ops::Range<usize>>,
) -> Value {
    let module_id = player
        .dotwork()
        .and_then(|b| b.skin.document.nodes.iter().find(|n| n.id == spec.node))
        .map(|n| n.module.as_str())
        .or_else(|| {
            player
                .published()
                .and_then(|b| b.document.nodes.iter().find(|n| n.id == spec.node))
                .map(|n| n.module.as_str())
        })
        .unwrap_or("");
    let shader_key = spec.shader.as_deref().unwrap_or(module_id);
    let shader = player.shader(shader_key).or_else(|| player.shader(module_id));
    let frame_layout_bytes = player
        .frame_layout_bytes(shader_key)
        .or_else(|| player.frame_layout_bytes(module_id))
        .unwrap_or(dotwork_runtime::eval::FRAME_RECORD_BYTES);

    let inputs: Vec<Value> = spec
        .inputs
        .iter()
        .map(|inp| {
            let source = match &inp.from {
                InputSource::Pass { pass, port } => json!({ "kind": "pass", "passIndex": pass, "port": port }),
                InputSource::Baked { pass, port } => json!({ "kind": "baked", "pass": pass, "port": port }),
                InputSource::Slot(slot) => json!({ "kind": "slot", "slot": slot }),
                InputSource::Feedback => json!({ "kind": "feedback" }),
            };
            json!({
                "port": inp.port,
                "textureSlot": inp.texture_slot,
                "source": source,
            })
        })
        .collect();

    let feedback = spec.feedback.as_ref().map(|fb| {
        json!({
            "onResize": on_resize_str(fb.on_resize),
            "warmupFrames": fb.warmup_frames,
        })
    });

    json!({
        "id": spec.id,
        "node": spec.node,
        "module": module_id,
        "shaderKey": shader_key,
        "output": {
            "id": spec.output,
            "format": format_str(spec.format),
            "scale": spec.scale,
            "colorSpace": color_space_str(spec.color_space.unwrap_or(match spec.format {
                PassFormat::Rgba8Unorm => PassColorSpace::Srgb,
                PassFormat::Rgba16Float => PassColorSpace::Linear,
            })),
        },
        "feedback": feedback,
        "inputs": inputs,
        "frameLayoutBytes": frame_layout_bytes,
        "frameOffset": frame_range.as_ref().map(|r| r.start),
        "frameLen": frame_range.as_ref().map(|r| r.len()),
        "paramsOffset": params_range.as_ref().map(|r| r.start),
        "paramsLen": params_range.as_ref().map(|r| r.len()),
        "metalMsl": shader.and_then(|s| s.targets.metal_msl.as_deref()),
        "glslEs300": shader.and_then(|s| s.targets.glsl_es300.as_deref()),
        "wgsl": shader.and_then(|s| s.targets.wgsl.as_deref()),
    })
}

#[no_mangle]
pub unsafe extern "C" fn dotwork_player_string_free(ptr: *mut c_char) {
    if !ptr.is_null() {
        let _ = catch_unwind(AssertUnwindSafe(|| {
            drop(CString::from_raw(ptr));
        }));
    }
}

#[no_mangle]
pub extern "C" fn dotwork_player_last_error() -> *const c_char {
    LAST_ERROR
        .try_with(|slot| {
            slot.try_borrow()
                .map(|g| g.as_ptr())
                .unwrap_or(EMPTY_CSTR.as_ptr() as *const c_char)
        })
        .unwrap_or(EMPTY_CSTR.as_ptr() as *const c_char)
}

#[no_mangle]
pub unsafe extern "C" fn dotwork_player_preflight_json(bytes: *const u8, len: usize) -> *mut c_char {
    let result = catch_unwind(AssertUnwindSafe(|| {
        clear_last_error();
        if bytes.is_null() || len == 0 {
            return Err("Empty bundle bytes.".to_string());
        }
        if len > isize::MAX as usize {
            return Err("Bundle length exceeds isize::MAX.".to_string());
        }
        let data = slice::from_raw_parts(bytes, len);
        if data.starts_with(b"PK\x03\x04") {
            return Err("ZIP container passed directly to preflight; unpack bundle.json first.".to_string());
        }
        let text = std::str::from_utf8(data).map_err(|_| "Bundle JSON is not valid UTF-8.".to_string())?;
        let bundle = DotworkBundle::from_json(text).map_err(|e| e.to_string())?;
        let pre = Player::preflight(&bundle, NATIVE_CAPABILITIES).map_err(|e| e.message)?;
        let out = json!({
            "playable": pre.playable(),
            "required": pre.required.capabilities.iter().map(|c| c.as_str()).collect::<Vec<_>>(),
            "declared": pre.required.declared,
            "missing": pre.missing.iter().map(|c| c.as_str()).collect::<Vec<_>>(),
            "poster": pre.poster.map(|(k, a)| json!({
                "key": k,
                "mimeType": a.mime_type,
                "chunk": a.chunk,
                "bytes": a.bytes,
            })),
        });
        Ok(out.to_string())
    }));
    match result {
        Ok(Ok(json_text)) => into_c_string(json_text),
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
pub unsafe extern "C" fn dotwork_player_create_from_json(
    bytes: *const u8,
    len: usize,
    options_json_or_null: *const c_char,
) -> *mut DotworkPlayerHandle {
    let result = catch_unwind(AssertUnwindSafe(|| {
        clear_last_error();
        if bytes.is_null() || len == 0 {
            return Err("Empty bundle bytes.".to_string());
        }
        if len > isize::MAX as usize {
            return Err("Bundle length exceeds isize::MAX.".to_string());
        }
        let data = slice::from_raw_parts(bytes, len);
        let opts_str = read_optional_c_str(options_json_or_null, "options_json")?;
        let opts = parse_options(opts_str)?;
        let player = Player::from_bytes(data, opts).map_err(|e| e.message)?;
        Ok(Box::into_raw(Box::new(DotworkPlayerHandle { player })))
    }));
    match result {
        Ok(Ok(handle)) => handle,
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
pub unsafe extern "C" fn dotwork_player_destroy(handle: *mut DotworkPlayerHandle) {
    if !handle.is_null() {
        let _ = catch_unwind(AssertUnwindSafe(|| {
            drop(Box::from_raw(handle));
        }));
    }
}

#[no_mangle]
pub unsafe extern "C" fn dotwork_player_interface_json(handle: *const DotworkPlayerHandle) -> *mut c_char {
    let result = catch_unwind(AssertUnwindSafe(|| {
        clear_last_error();
        let Some(h) = handle.as_ref() else {
            return Err("Null player handle.".to_string());
        };
        let mut obj = match h.player.interface().to_value() {
            Value::Object(m) => m,
            _ => Map::new(),
        };
        obj.insert("runtimeClass".to_string(), json!(h.player.runtime_class()));
        if let Some(hash) = h.player.skin_hash() {
            obj.insert("skinHash".to_string(), json!(hash));
        }
        Ok(Value::Object(obj).to_string())
    }));
    match result {
        Ok(Ok(text)) => into_c_string(text),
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
pub unsafe extern "C" fn dotwork_player_passes_json(handle: *const DotworkPlayerHandle) -> *mut c_char {
    let result = catch_unwind(AssertUnwindSafe(|| {
        clear_last_error();
        let Some(h) = handle.as_ref() else {
            return Err("Null player handle.".to_string());
        };
        let (arena_len, passes): (Option<usize>, Vec<Value>) = if let Some(plan) = h.player.frame_plan() {
            let list = plan
                .layouts()
                .map(|layout| {
                    pass_to_json(
                        &h.player,
                        &layout.spec,
                        Some(layout.frame.clone()),
                        Some(layout.params.clone()),
                    )
                })
                .collect();
            (Some(plan.arena_len()), list)
        } else {
            let specs = h.player.frame_passes().map_err(|e| e.message.clone())?;
            let list = specs.iter().map(|spec| pass_to_json(&h.player, spec, None, None)).collect();
            (None, list)
        };
        let out = json!({
            "arenaLen": arena_len,
            "passes": passes,
        });
        Ok(out.to_string())
    }));
    match result {
        Ok(Ok(text)) => into_c_string(text),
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
pub unsafe extern "C" fn dotwork_player_media_json(handle: *const DotworkPlayerHandle) -> *mut c_char {
    let result = catch_unwind(AssertUnwindSafe(|| {
        clear_last_error();
        let Some(h) = handle.as_ref() else {
            return Err("Null player handle.".to_string());
        };
        let assets: Vec<Value> = h.player.media().iter().map(|m| m.to_value()).collect();
        Ok(json!({ "assets": assets }).to_string())
    }));
    match result {
        Ok(Ok(text)) => into_c_string(text),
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

fn status_result(res: std::thread::Result<Result<(), (i32, String)>>) -> i32 {
    match res {
        Ok(Ok(())) => 0,
        Ok(Err((code, msg))) => {
            set_last_error(msg);
            code
        }
        Err(payload) => {
            set_last_error(panic_message(payload));
            -1
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn dotwork_player_set_param_json(
    handle: *mut DotworkPlayerHandle,
    id: *const c_char,
    value_json: *const c_char,
) -> i32 {
    status_result(catch_unwind(AssertUnwindSafe(|| {
        clear_last_error();
        let Some(h) = handle.as_mut() else {
            return Err((-1, "Null player handle.".to_string()));
        };
        let id = read_c_str(id, "id").map_err(|e| (-1, e))?;
        let raw = read_c_str(value_json, "value_json").map_err(|e| (-1, e))?;
        let val: Value = serde_json::from_str(raw).map_err(|e| (5, format!("Invalid param JSON: {e}")))?;
        h.player.set_param(id, val).map_err(|e| (e.kind.code(), e.message))?;
        Ok(())
    })))
}

#[no_mangle]
pub unsafe extern "C" fn dotwork_player_clear_param(
    handle: *mut DotworkPlayerHandle,
    id: *const c_char,
) -> i32 {
    status_result(catch_unwind(AssertUnwindSafe(|| {
        clear_last_error();
        let Some(h) = handle.as_mut() else {
            return Err((-1, "Null player handle.".to_string()));
        };
        let id = read_c_str(id, "id").map_err(|e| (-1, e))?;
        h.player.clear_param(id).map_err(|e| (e.kind.code(), e.message))?;
        Ok(())
    })))
}

#[no_mangle]
pub unsafe extern "C" fn dotwork_player_set_role(
    handle: *mut DotworkPlayerHandle,
    role: *const c_char,
    hex: *const c_char,
) -> i32 {
    status_result(catch_unwind(AssertUnwindSafe(|| {
        clear_last_error();
        let Some(h) = handle.as_mut() else {
            return Err((-1, "Null player handle.".to_string()));
        };
        let role = read_c_str(role, "role").map_err(|e| (-1, e))?;
        let hex = read_c_str(hex, "hex").map_err(|e| (-1, e))?;
        h.player.set_role(role, hex).map_err(|e| (e.kind.code(), e.message))?;
        Ok(())
    })))
}

#[no_mangle]
pub unsafe extern "C" fn dotwork_player_go_to_scene_json(
    handle: *mut DotworkPlayerHandle,
    scene_id: *const c_char,
    transition_json_or_null: *const c_char,
) -> i32 {
    status_result(catch_unwind(AssertUnwindSafe(|| {
        clear_last_error();
        let Some(h) = handle.as_mut() else {
            return Err((-1, "Null player handle.".to_string()));
        };
        let scene_id = read_c_str(scene_id, "scene_id").map_err(|e| (-1, e))?;
        let transition_str = read_optional_c_str(transition_json_or_null, "transition_json").map_err(|e| (-1, e))?;
        let transition = match transition_str.filter(|s| !s.trim().is_empty()) {
            Some(raw) => {
                let v: Value = serde_json::from_str(raw).map_err(|e| (5, format!("Invalid transition JSON: {e}")))?;
                Some(SceneTransitionRequest::from_value(&v))
            }
            None => None,
        };
        h.player
            .go_to_scene(scene_id, transition.as_ref())
            .map_err(|e| (e.kind.code(), e.message))?;
        Ok(())
    })))
}

#[no_mangle]
pub unsafe extern "C" fn dotwork_player_set_states_json(
    handle: *mut DotworkPlayerHandle,
    pins_json: *const c_char,
) -> i32 {
    status_result(catch_unwind(AssertUnwindSafe(|| {
        clear_last_error();
        let Some(h) = handle.as_mut() else {
            return Err((-1, "Null player handle.".to_string()));
        };
        let raw = read_c_str(pins_json, "pins_json").map_err(|e| (-1, e))?;
        let v: Value = serde_json::from_str(raw).map_err(|e| (5, format!("Invalid states JSON: {e}")))?;
        let Some(obj) = v.as_object() else {
            return Err((5, "States JSON must be an object mapping layer to state.".to_string()));
        };
        let mut owned: Vec<(String, String)> = Vec::with_capacity(obj.len());
        for (layer, state) in obj {
            let Some(st) = state.as_str() else {
                return Err((5, format!("State for layer \"{layer}\" must be a string.")));
            };
            owned.push((layer.clone(), st.to_string()));
        }
        let refs: Vec<(&str, &str)> = owned.iter().map(|(l, s)| (l.as_str(), s.as_str())).collect();
        h.player.set_states(&refs).map_err(|e| (e.kind.code(), e.message))?;
        Ok(())
    })))
}

#[no_mangle]
pub unsafe extern "C" fn dotwork_player_set_driver(
    handle: *mut DotworkPlayerHandle,
    id: *const c_char,
    value: f64,
) -> i32 {
    status_result(catch_unwind(AssertUnwindSafe(|| {
        clear_last_error();
        let Some(h) = handle.as_mut() else {
            return Err((-1, "Null player handle.".to_string()));
        };
        let id = read_c_str(id, "id").map_err(|e| (-1, e))?;
        h.player.set_driver(id, value).map_err(|e| (e.kind.code(), e.message))?;
        Ok(())
    })))
}

#[no_mangle]
pub unsafe extern "C" fn dotwork_player_fire_cue(
    handle: *mut DotworkPlayerHandle,
    id: *const c_char,
) -> i32 {
    status_result(catch_unwind(AssertUnwindSafe(|| {
        clear_last_error();
        let Some(h) = handle.as_mut() else {
            return Err((-1, "Null player handle.".to_string()));
        };
        let id = read_c_str(id, "id").map_err(|e| (-1, e))?;
        h.player.fire_cue(id).map_err(|e| (e.kind.code(), e.message))?;
        Ok(())
    })))
}

#[no_mangle]
pub unsafe extern "C" fn dotwork_player_roll_json(
    handle: *mut DotworkPlayerHandle,
    seed_or_null: *const c_char,
    mode: *const c_char,
) -> *mut c_char {
    let result = catch_unwind(AssertUnwindSafe(|| {
        clear_last_error();
        let Some(h) = handle.as_mut() else {
            return Err("Null player handle.".to_string());
        };
        let seed = read_optional_c_str(seed_or_null, "seed")?;
        let mode_str = read_optional_c_str(mode, "mode")?.unwrap_or("sweet_only");
        let parsed = RollMode::parse(mode_str).ok_or_else(|| format!("Unknown roll mode \"{mode_str}\"."))?;
        let rolls = h.player.roll(seed, parsed);
        let mut values = Map::new();
        for nr in &rolls {
            for rolled in &nr.result.rolled {
                values.insert(rolled.id.clone(), rolled.value.clone());
            }
        }
        let out = json!({
            "seed": h.player.seed(),
            "values": values,
        });
        Ok(out.to_string())
    }));
    match result {
        Ok(Ok(text)) => into_c_string(text),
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
pub unsafe extern "C" fn dotwork_player_take_events_json(handle: *mut DotworkPlayerHandle) -> *mut c_char {
    let result = catch_unwind(AssertUnwindSafe(|| {
        clear_last_error();
        let Some(h) = handle.as_mut() else {
            return Err("Null player handle.".to_string());
        };
        let events: Vec<Value> = h
            .player
            .take_events()
            .into_iter()
            .map(|ev| match ev {
                PlayerEvent::Cue { id, source } => json!({
                    "type": "cue",
                    "id": id,
                    "source": match source {
                        CueSource::Host => "host",
                        CueSource::Crossing => "crossing",
                    },
                }),
                PlayerEvent::Scene { id } => json!({
                    "type": "scene",
                    "id": id,
                }),
            })
            .collect();
        Ok(Value::Array(events).to_string())
    }));
    match result {
        Ok(Ok(text)) => into_c_string(text),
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
pub unsafe extern "C" fn dotwork_player_set_surface(
    handle: *mut DotworkPlayerHandle,
    width_pts: f64,
    height_pts: f64,
    scale: f64,
    mm_per_point: f64,
) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        if let Some(h) = handle.as_mut() {
            let mm = if mm_per_point > 0.0 && mm_per_point.is_finite() { Some(mm_per_point) } else { None };
            h.player.set_surface(width_pts, height_pts, scale, mm);
        }
    }));
}

#[no_mangle]
pub unsafe extern "C" fn dotwork_player_advance(handle: *mut DotworkPlayerHandle, dt_secs: f64) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        if let Some(h) = handle.as_mut() {
            h.player.advance(dt_secs);
        }
    }));
}

#[no_mangle]
pub unsafe extern "C" fn dotwork_player_set_time(handle: *mut DotworkPlayerHandle, secs: f64) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        if let Some(h) = handle.as_mut() {
            h.player.set_time(secs);
        }
    }));
}

#[no_mangle]
pub unsafe extern "C" fn dotwork_player_set_playing(handle: *mut DotworkPlayerHandle, playing: bool) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        if let Some(h) = handle.as_mut() {
            if playing {
                h.player.play();
            } else {
                h.player.pause();
            }
        }
    }));
}

#[no_mangle]
pub unsafe extern "C" fn dotwork_player_set_calm(handle: *mut DotworkPlayerHandle, calm: bool) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        if let Some(h) = handle.as_mut() {
            h.player.set_calm(calm);
        }
    }));
}

#[no_mangle]
pub unsafe extern "C" fn dotwork_player_open_frame_plan(
    handle: *mut DotworkPlayerHandle,
    y_sign: f32,
    offset_alignment: usize,
    out_arena_len: *mut usize,
    out_pass_count: *mut usize,
) -> i32 {
    status_result(catch_unwind(AssertUnwindSafe(|| {
        clear_last_error();
        let Some(h) = handle.as_mut() else {
            return Err((-1, "Null player handle.".to_string()));
        };
        let arena_len = h
            .player
            .open_frame_plan(y_sign, offset_alignment)
            .map_err(|e| (e.kind.code(), e.message))?;
        let pass_count = h.player.frame_plan().map_or(0, |p| p.layouts().count());
        if !out_arena_len.is_null() {
            *out_arena_len = arena_len;
        }
        if !out_pass_count.is_null() {
            *out_pass_count = pass_count;
        }
        Ok(())
    })))
}

/// 60/120fps hot path: zero heap allocations on valid calls.
#[no_mangle]
pub unsafe extern "C" fn dotwork_player_eval_frame_into(
    handle: *mut DotworkPlayerHandle,
    arena_ptr: *mut u8,
    arena_len: usize,
    out_flags: *mut DotworkPassFrameFlags,
    max_passes: usize,
    out_frame_rate_hz: *mut u32,
) -> i32 {
    let res = catch_unwind(AssertUnwindSafe(|| -> i32 {
        let Some(h) = handle.as_mut() else {
            set_last_error("Null player handle.");
            return -1;
        };
        if arena_ptr.is_null() && arena_len > 0 {
            set_last_error("Null arena pointer.");
            return -1;
        }
        if arena_len > isize::MAX as usize {
            set_last_error("Arena length exceeds isize::MAX.");
            return -1;
        }
        clear_last_error();
        let arena = if arena_len == 0 {
            &mut []
        } else {
            slice::from_raw_parts_mut(arena_ptr, arena_len)
        };
        match h.player.eval_frame_into(arena) {
            Ok(write) => {
                if !out_flags.is_null() && max_passes > 0 {
                    let count = write.passes.len().min(max_passes);
                    let flags_slice = slice::from_raw_parts_mut(out_flags, count);
                    for (dst, pw) in flags_slice.iter_mut().zip(write.passes.iter()) {
                        let (fb_clear, fb_warmup, fb_resample) = match pw.feedback {
                            Some(fb) => (
                                u8::from(fb.clear),
                                fb.warmup_frames.min(u32::from(u8::MAX)) as u8,
                                u8::from(fb.resample),
                            ),
                            None => (0, 0, 0),
                        };
                        *dst = DotworkPassFrameFlags {
                            params_changed: u8::from(pw.params_dirty),
                            feedback_clear: fb_clear,
                            feedback_warmup_frames: fb_warmup,
                            feedback_resample: fb_resample,
                            width_px: pw.pixels[0],
                            height_px: pw.pixels[1],
                        };
                    }
                }
                if !out_frame_rate_hz.is_null() {
                    *out_frame_rate_hz = h.player.frame_rate().hz();
                }
                0
            }
            Err(e) => {
                let code = e.kind.code();
                set_last_error(e.message);
                code
            }
        }
    }));
    match res {
        Ok(code) => code,
        Err(payload) => {
            set_last_error(panic_message(payload));
            -1
        }
    }
}

/* ============================================================================
 * Single-source Rust Brushwork C ABI (Apple Metal + Android GLES3/Vulkan)
 * ============================================================================ */

pub struct DotworkBrushworkHandle {
    engine: dotwork_runtime::brushwork::BrushworkEngine,
}

#[no_mangle]
pub unsafe extern "C" fn dotwork_brushwork_create_from_json(
    book_bytes: *const u8,
    book_len: usize,
    max_instances: usize,
) -> *mut DotworkBrushworkHandle {
    let res = catch_unwind(AssertUnwindSafe(|| {
        clear_last_error();
        if book_bytes.is_null() || book_len == 0 {
            return Err("Empty Brushwork book JSON.".to_string());
        }
        let bytes = slice::from_raw_parts(book_bytes, book_len);
        let engine = dotwork_runtime::brushwork::BrushworkEngine::from_book_json_bytes(
            bytes,
            max_instances,
        )?;
        Ok(Box::into_raw(Box::new(DotworkBrushworkHandle { engine })))
    }));
    match res {
        Ok(Ok(ptr)) => ptr,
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
pub unsafe extern "C" fn dotwork_brushwork_destroy(handle: *mut DotworkBrushworkHandle) {
    if !handle.is_null() {
        let _ = catch_unwind(AssertUnwindSafe(|| {
            drop(Box::from_raw(handle));
        }));
    }
}

#[no_mangle]
pub unsafe extern "C" fn dotwork_brushwork_scenes_json(
    handle: *const DotworkBrushworkHandle,
) -> *mut c_char {
    let res = catch_unwind(AssertUnwindSafe(|| {
        clear_last_error();
        let Some(h) = handle.as_ref() else {
            return Err("Null brushwork handle.".to_string());
        };
        let names = h.engine.scene_names();
        Ok(serde_json::to_string(&names).unwrap_or_else(|_| "[]".to_string()))
    }));
    match res {
        Ok(Ok(text)) => into_c_string(text),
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
pub unsafe extern "C" fn dotwork_brushwork_total_dots(
    handle: *const DotworkBrushworkHandle,
) -> usize {
    catch_unwind(AssertUnwindSafe(|| {
        handle.as_ref().map(|h| h.engine.total_painting_dots()).unwrap_or(0)
    }))
    .unwrap_or(0)
}

#[no_mangle]
pub unsafe extern "C" fn dotwork_brushwork_set_pointer(
    handle: *mut DotworkBrushworkHandle,
    x_norm: f64,
    y_norm: f64,
    active: bool,
    down: bool,
) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        if let Some(h) = handle.as_mut() {
            h.engine.set_pointer(x_norm, y_norm, active, down);
        }
    }));
}

#[no_mangle]
pub unsafe extern "C" fn dotwork_brushwork_step(
    handle: *mut DotworkBrushworkHandle,
    time_secs: f64,
    dt_secs: f64,
    width_px: f64,
    height_px: f64,
    scene_id_or_null: *const c_char,
    has_storyboard: bool,
    storyboard: f64,
    calm: bool,
    out_instance_count: *mut usize,
    out_scene_index: *mut usize,
) -> i32 {
    let res = catch_unwind(AssertUnwindSafe(|| {
        clear_last_error();
        let Some(h) = handle.as_mut() else {
            set_last_error("Null brushwork handle.");
            return -1;
        };
        let scene_id = if scene_id_or_null.is_null() {
            None
        } else {
            CStr::from_ptr(scene_id_or_null).to_str().ok()
        };
        let sb = if has_storyboard { Some(storyboard) } else { None };
        let summary = h
            .engine
            .step(time_secs, dt_secs, width_px, height_px, scene_id, sb, calm);
        if !out_instance_count.is_null() {
            *out_instance_count = summary.instance_count;
        }
        if !out_scene_index.is_null() {
            *out_scene_index = summary.scene_index;
        }
        0
    }));
    match res {
        Ok(code) => code,
        Err(payload) => {
            set_last_error(panic_message(payload));
            -1
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn dotwork_brushwork_instances_ptr(
    handle: *const DotworkBrushworkHandle,
    out_byte_len: *mut usize,
) -> *const u8 {
    let res = catch_unwind(AssertUnwindSafe(|| {
        let Some(h) = handle.as_ref() else {
            if !out_byte_len.is_null() {
                *out_byte_len = 0;
            }
            return ptr::null();
        };
        let bytes = h.engine.instance_bytes();
        if !out_byte_len.is_null() {
            *out_byte_len = bytes.len();
        }
        if bytes.is_empty() { ptr::null() } else { bytes.as_ptr() }
    }));
    res.unwrap_or(ptr::null())
}

#[no_mangle]
pub unsafe extern "C" fn dotwork_brushwork_params_ptr(
    handle: *const DotworkBrushworkHandle,
    out_float_count: *mut usize,
) -> *const f32 {
    let res = catch_unwind(AssertUnwindSafe(|| {
        let Some(h) = handle.as_ref() else {
            if !out_float_count.is_null() {
                *out_float_count = 0;
            }
            return ptr::null();
        };
        let params = h.engine.params_f32();
        if !out_float_count.is_null() {
            *out_float_count = params.len();
        }
        params.as_ptr()
    }));
    res.unwrap_or(ptr::null())
}

#[no_mangle]
pub unsafe extern "C" fn dotwork_brushwork_entities_json(
    handle: *const DotworkBrushworkHandle,
) -> *mut c_char {
    let res = catch_unwind(AssertUnwindSafe(|| {
        clear_last_error();
        let Some(h) = handle.as_ref() else {
            return Err("Null brushwork handle.".to_string());
        };
        let ids = h.engine.entity_ids();
        Ok(serde_json::to_string(&ids).unwrap_or_else(|_| "[]".to_string()))
    }));
    match res {
        Ok(Ok(text)) => into_c_string(text),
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
pub unsafe extern "C" fn dotwork_brushwork_entity_bounds_ptr(
    handle: *const DotworkBrushworkHandle,
    out_count: *mut usize,
) -> *const dotwork_runtime::brushwork::BrushworkEntityBounds {
    let res = catch_unwind(AssertUnwindSafe(|| {
        let Some(h) = handle.as_ref() else {
            if !out_count.is_null() {
                *out_count = 0;
            }
            return ptr::null();
        };
        let bounds = h.engine.entity_bounds();
        if !out_count.is_null() {
            *out_count = bounds.len();
        }
        if bounds.is_empty() { ptr::null() } else { bounds.as_ptr() }
    }));
    res.unwrap_or(ptr::null())
}

#[no_mangle]
pub unsafe extern "C" fn dotwork_brushwork_set_entity_override(
    handle: *mut DotworkBrushworkHandle,
    entity_index: usize,
    scale_mul: f32,
    alpha_mul: f32,
    offset_x: f32,
    offset_y: f32,
) -> i32 {
    catch_unwind(AssertUnwindSafe(|| {
        let Some(h) = handle.as_mut() else {
            return -1;
        };
        if h.engine
            .set_entity_override(entity_index, scale_mul, alpha_mul, offset_x, offset_y)
        {
            0
        } else {
            -1
        }
    }))
    .unwrap_or(-1)
}

#[no_mangle]
pub unsafe extern "C" fn dotwork_brushwork_clear_entity_override(
    handle: *mut DotworkBrushworkHandle,
    entity_index: usize,
) -> i32 {
    catch_unwind(AssertUnwindSafe(|| {
        let Some(h) = handle.as_mut() else {
            return -1;
        };
        if h.engine.clear_entity_override(entity_index) {
            0
        } else {
            -1
        }
    }))
    .unwrap_or(-1)
}

#[repr(C)]
pub struct DotworkAssetEntry {
    pub key: *const c_char,
    pub bytes: *const u8,
    pub len: usize,
}

#[no_mangle]
pub unsafe extern "C" fn dotwork_brushwork_create_with_assets(
    book_bytes: *const u8,
    book_len: usize,
    assets: *const DotworkAssetEntry,
    asset_count: usize,
    max_instances: usize,
) -> *mut DotworkBrushworkHandle {
    let res = catch_unwind(AssertUnwindSafe(|| {
        clear_last_error();
        if book_bytes.is_null() || book_len == 0 {
            return Err("Empty Brushwork book JSON.".to_string());
        }
        let bytes = slice::from_raw_parts(book_bytes, book_len);
        let mut table: std::collections::HashMap<&str, &[u8]> =
            std::collections::HashMap::with_capacity(asset_count);
        if asset_count > 0 && !assets.is_null() {
            let entries = slice::from_raw_parts(assets, asset_count);
            for entry in entries {
                if entry.key.is_null() || entry.bytes.is_null() || entry.len == 0 {
                    continue;
                }
                if let Ok(key) = CStr::from_ptr(entry.key).to_str() {
                    let data = slice::from_raw_parts(entry.bytes, entry.len);
                    table.insert(key, data);
                }
            }
        }
        let engine = dotwork_runtime::brushwork::BrushworkEngine::from_book_json_bytes_with_assets(
            bytes,
            |k| table.get(k).copied(),
            max_instances,
        )?;
        Ok(Box::into_raw(Box::new(DotworkBrushworkHandle { engine })))
    }));
    match res {
        Ok(Ok(ptr)) => ptr,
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
pub unsafe extern "C" fn dotwork_brushwork_instance_stride_bytes() -> usize {
    dotwork_runtime::brushwork::BRUSHWORK_INSTANCE_STRIDE_BYTES
}

#[no_mangle]
pub unsafe extern "C" fn dotwork_brushwork_params_f32_count() -> usize {
    dotwork_runtime::brushwork::BRUSHWORK_PARAMS_F32_COUNT
}

#[no_mangle]
pub unsafe extern "C" fn dotwork_brushwork_step_between(
    handle: *mut DotworkBrushworkHandle,
    time_secs: f64,
    dt_secs: f64,
    width_px: f64,
    height_px: f64,
    from: usize,
    to: usize,
    progress: f64,
    calm: bool,
    out_instance_count: *mut usize,
    out_scene_index: *mut usize,
) -> i32 {
    let res = catch_unwind(AssertUnwindSafe(|| {
        clear_last_error();
        let Some(h) = handle.as_mut() else {
            set_last_error("Null brushwork handle.");
            return -1;
        };
        let summary = h
            .engine
            .step_between(time_secs, dt_secs, width_px, height_px, from, to, progress, calm);
        if !out_instance_count.is_null() {
            *out_instance_count = summary.instance_count;
        }
        if !out_scene_index.is_null() {
            *out_scene_index = summary.scene_index;
        }
        0
    }));
    match res {
        Ok(code) => code,
        Err(payload) => {
            set_last_error(panic_message(payload));
            -1
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn dotwork_brushwork_set_transition(
    handle: *mut DotworkBrushworkHandle,
    mode: *const c_char,
    strength: f64,
    fade: f64,
    seed: u32,
) -> bool {
    catch_unwind(AssertUnwindSafe(|| {
        let Some(h) = handle.as_mut() else {
            return false;
        };
        if mode.is_null() {
            return false;
        }
        let Ok(mode_str) = CStr::from_ptr(mode).to_str() else {
            return false;
        };
        h.engine.set_transition(mode_str, strength, fade, seed)
    }))
    .unwrap_or(false)
}

#[no_mangle]
pub unsafe extern "C" fn dotwork_brushwork_transition_duration(
    handle: *const DotworkBrushworkHandle,
    from: usize,
    to: usize,
) -> f64 {
    catch_unwind(AssertUnwindSafe(|| {
        handle
            .as_ref()
            .map(|h| h.engine.transition_duration(from, to))
            .unwrap_or(0.0)
    }))
    .unwrap_or(0.0)
}

#[no_mangle]
pub unsafe extern "C" fn dotwork_brushwork_pick_entity(
    handle: *const DotworkBrushworkHandle,
    x_px: f32,
    y_px: f32,
    tolerance_px: f32,
) -> i32 {
    catch_unwind(AssertUnwindSafe(|| {
        let Some(h) = handle.as_ref() else {
            return -1;
        };
        match h.engine.pick_entity(x_px, y_px, tolerance_px) {
            Some(idx) => i32::try_from(idx).unwrap_or(-1),
            None => -1,
        }
    }))
    .unwrap_or(-1)
}

#[no_mangle]
pub unsafe extern "C" fn dotwork_brushwork_entity_ranges_ptr(
    handle: *const DotworkBrushworkHandle,
    out_count: *mut usize,
) -> *const dotwork_runtime::brushwork::BrushworkEntityRange {
    let res = catch_unwind(AssertUnwindSafe(|| {
        let Some(h) = handle.as_ref() else {
            if !out_count.is_null() {
                *out_count = 0;
            }
            return ptr::null();
        };
        let ranges = h.engine.entity_ranges();
        if !out_count.is_null() {
            *out_count = ranges.len();
        }
        if ranges.is_empty() { ptr::null() } else { ranges.as_ptr() }
    }));
    res.unwrap_or(ptr::null())
}

#[no_mangle]
pub unsafe extern "C" fn dotwork_brushwork_set_stroke_controls(
    handle: *mut DotworkBrushworkHandle,
    life: f32,
    length: f32,
    size: f32,
) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        if let Some(h) = handle.as_mut() {
            h.engine.set_stroke_controls(life, length, size);
        }
    }));
}

#[no_mangle]
pub unsafe extern "C" fn dotwork_brushwork_set_swirl(
    handle: *mut DotworkBrushworkHandle,
    scene: usize,
    id: *const c_char,
    arrow_index: usize,
    speed: f64,
    width: f64,
    time: f64,
) -> bool {
    catch_unwind(AssertUnwindSafe(|| {
        let Some(h) = handle.as_mut() else {
            return false;
        };
        if id.is_null() {
            return false;
        }
        let Ok(id_str) = CStr::from_ptr(id).to_str() else {
            return false;
        };
        h.engine
            .set_swirl(scene, id_str, arrow_index, speed, width, time)
    }))
    .unwrap_or(false)
}

#[no_mangle]
pub unsafe extern "C" fn dotwork_brushwork_clear_all_entity_overrides(
    handle: *mut DotworkBrushworkHandle,
) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        if let Some(h) = handle.as_mut() {
            h.engine.clear_all_entity_overrides();
        }
    }));
}
