//! Stateless C ABI entry points for `DotworkCompiler` (macOS only).

#![allow(clippy::missing_safety_doc)]

use std::ffi::{c_char, CStr, CString};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::Path;

use serde_json::{json, Value};

use crate::{check_path, compile_request, inspect_path};

fn into_c_string(text: String) -> *mut c_char {
    let clean = text.replace('\0', " ");
    CString::new(clean)
        .unwrap_or_else(|_| CString::new(r#"{"ok":false,"error":"CString encoding error"}"#).unwrap())
        .into_raw()
}

fn panic_json(payload: Box<dyn std::any::Any + Send>) -> *mut c_char {
    let msg = if let Some(s) = payload.downcast_ref::<&str>() {
        format!("internal panic: {s}")
    } else if let Some(s) = payload.downcast_ref::<String>() {
        format!("internal panic: {s}")
    } else {
        "internal panic".to_string()
    };
    into_c_string(json!({ "ok": false, "error": msg }).to_string())
}

#[no_mangle]
pub unsafe extern "C" fn dotwork_compiler_string_free(ptr: *mut c_char) {
    if !ptr.is_null() {
        let _ = catch_unwind(AssertUnwindSafe(|| {
            drop(CString::from_raw(ptr));
        }));
    }
}

#[no_mangle]
pub unsafe extern "C" fn dotwork_compiler_compile_json(request_json: *const c_char) -> *mut c_char {
    let res = catch_unwind(AssertUnwindSafe(|| {
        if request_json.is_null() {
            return json!({ "ok": false, "error": "Null request_json pointer." }).to_string();
        }
        let Ok(raw) = CStr::from_ptr(request_json).to_str() else {
            return json!({ "ok": false, "error": "request_json is not valid UTF-8." }).to_string();
        };
        let req: Value = match serde_json::from_str(raw) {
            Ok(v) => v,
            Err(e) => return json!({ "ok": false, "error": format!("Invalid request JSON: {e}") }).to_string(),
        };
        compile_request(&req).to_string()
    }));
    match res {
        Ok(text) => into_c_string(text),
        Err(payload) => panic_json(payload),
    }
}

#[no_mangle]
pub unsafe extern "C" fn dotwork_compiler_check_json(path: *const c_char) -> *mut c_char {
    let res = catch_unwind(AssertUnwindSafe(|| {
        if path.is_null() {
            return json!({ "ok": false, "error": "Null path pointer." }).to_string();
        }
        let Ok(raw) = CStr::from_ptr(path).to_str() else {
            return json!({ "ok": false, "error": "path is not valid UTF-8." }).to_string();
        };
        check_path(Path::new(raw)).to_string()
    }));
    match res {
        Ok(text) => into_c_string(text),
        Err(payload) => panic_json(payload),
    }
}

#[no_mangle]
pub unsafe extern "C" fn dotwork_compiler_inspect_json(path: *const c_char) -> *mut c_char {
    let res = catch_unwind(AssertUnwindSafe(|| {
        if path.is_null() {
            return json!({ "ok": false, "error": "Null path pointer." }).to_string();
        }
        let Ok(raw) = CStr::from_ptr(path).to_str() else {
            return json!({ "ok": false, "error": "path is not valid UTF-8." }).to_string();
        };
        inspect_path(Path::new(raw)).to_string()
    }));
    match res {
        Ok(text) => into_c_string(text),
        Err(payload) => panic_json(payload),
    }
}
