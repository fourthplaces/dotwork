//! Feature-gated (`brushwork`) single-source Rust Brushwork C ABI for Apple Metal and
//! Android GLES3/Vulkan hosts.
//!
//! Lives inside the single `dotwork-player-ffi` staticlib (avoiding Rust `std` symbol
//! collisions on iOS/Android) while remaining 100% optional via `--no-default-features`
//! for shader-only native builds.

use std::ffi::{c_char, CStr};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::ptr;
use std::slice;

use dotwork_brushwork::brushwork::{
    BrushworkEngine, BrushworkEntityBounds, BrushworkEntityRange,
    BRUSHWORK_INSTANCE_STRIDE_BYTES, BRUSHWORK_PARAMS_F32_COUNT,
};

use super::{clear_last_error, into_c_string, panic_message, set_last_error};

pub struct DotworkBrushworkHandle {
    engine: BrushworkEngine,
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
        if book_len > isize::MAX as usize {
            return Err("Brushwork book JSON length exceeds isize::MAX.".to_string());
        }
        let bytes = slice::from_raw_parts(book_bytes, book_len);
        let engine = BrushworkEngine::from_book_json_bytes(bytes, max_instances)?;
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
) -> *const BrushworkEntityBounds {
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
        if book_len > isize::MAX as usize {
            return Err("Brushwork book JSON length exceeds isize::MAX.".to_string());
        }
        let bytes = slice::from_raw_parts(book_bytes, book_len);
        let table: std::collections::HashMap<&str, &[u8]> = if asset_count > 0 && !assets.is_null() {
            let max_bytes = asset_count.checked_mul(std::mem::size_of::<DotworkAssetEntry>());
            if max_bytes.map_or(true, |b| b > isize::MAX as usize) {
                return Err("Brushwork asset_count exceeds addressable slice limit.".to_string());
            }
            let entries = slice::from_raw_parts(assets, asset_count);
            let mut map = std::collections::HashMap::with_capacity(asset_count.min(4096));
            for entry in entries {
                if entry.key.is_null() || entry.bytes.is_null() || entry.len == 0 {
                    continue;
                }
                if entry.len > isize::MAX as usize {
                    return Err("Brushwork asset entry length exceeds isize::MAX.".to_string());
                }
                if let Ok(key) = CStr::from_ptr(entry.key).to_str() {
                    let data = slice::from_raw_parts(entry.bytes, entry.len);
                    map.insert(key, data);
                }
            }
            map
        } else {
            std::collections::HashMap::new()
        };
        let engine = BrushworkEngine::from_book_json_bytes_with_assets(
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
    BRUSHWORK_INSTANCE_STRIDE_BYTES
}

#[no_mangle]
pub unsafe extern "C" fn dotwork_brushwork_params_f32_count() -> usize {
    BRUSHWORK_PARAMS_F32_COUNT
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
) -> *const BrushworkEntityRange {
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

#[no_mangle]
pub unsafe extern "C" fn dotwork_brushwork_set_role_override(
    handle: *mut DotworkBrushworkHandle,
    role: *const c_char,
    hex: *const c_char,
) -> bool {
    catch_unwind(AssertUnwindSafe(|| {
        let Some(h) = handle.as_mut() else {
            return false;
        };
        if role.is_null() {
            return false;
        }
        let Ok(role_str) = CStr::from_ptr(role).to_str() else {
            return false;
        };
        let hex_opt = if hex.is_null() {
            None
        } else {
            match CStr::from_ptr(hex).to_str() {
                Ok(s) => Some(s),
                Err(_) => return false,
            }
        };
        h.engine.set_role_override(role_str, hex_opt).is_ok()
    }))
    .unwrap_or(false)
}

#[no_mangle]
pub unsafe extern "C" fn dotwork_brushwork_clear_role_overrides(
    handle: *mut DotworkBrushworkHandle,
) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        if let Some(h) = handle.as_mut() {
            h.engine.clear_role_overrides();
        }
    }));
}

#[no_mangle]
pub unsafe extern "C" fn dotwork_brushwork_apply_preview_patch_json(
    handle: *mut DotworkBrushworkHandle,
    json_bytes: *const u8,
    json_len: usize,
) -> bool {
    catch_unwind(AssertUnwindSafe(|| {
        clear_last_error();
        let Some(h) = handle.as_mut() else {
            set_last_error("Null Brushwork handle.".to_string());
            return false;
        };
        if json_bytes.is_null() || json_len == 0 {
            set_last_error("Empty Brushwork preview patch JSON.".to_string());
            return false;
        }
        if json_len > isize::MAX as usize {
            set_last_error("Brushwork preview patch JSON length exceeds isize::MAX.".to_string());
            return false;
        }
        let bytes = slice::from_raw_parts(json_bytes, json_len);
        let value: serde_json::Value = match serde_json::from_slice(bytes) {
            Ok(v) => v,
            Err(err) => {
                set_last_error(format!("Invalid Brushwork preview patch JSON: {err}"));
                return false;
            }
        };
        match h.engine.apply_preview_patch(&value) {
            Ok(()) => true,
            Err(msg) => {
                set_last_error(msg);
                false
            }
        }
    }))
    .unwrap_or_else(|payload| {
        set_last_error(panic_message(payload));
        false
    })
}

#[no_mangle]
pub unsafe extern "C" fn dotwork_brushwork_clear_preview_patch(
    handle: *mut DotworkBrushworkHandle,
) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        if let Some(h) = handle.as_mut() {
            h.engine.clear_preview_patch();
        }
    }));
}
