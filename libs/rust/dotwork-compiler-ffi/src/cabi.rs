//! Stateless C ABI entry points for `DotworkCompiler` (macOS only).

#![allow(clippy::missing_safety_doc)]

use std::ffi::{c_char, CStr, CString};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::Path;

use serde_json::{json, Value};

use crate::{check_path, compile_request, inspect_path};

fn into_c_string(text: String) -> *mut c_char {
    catch_unwind(AssertUnwindSafe(|| {
        let clean = text.replace('\0', " ");
        CString::new(clean)
            .unwrap_or_else(|_| CString::new(r#"{"ok":false,"error":"CString encoding error"}"#).unwrap())
            .into_raw()
    }))
    .unwrap_or(std::ptr::null_mut())
}

fn panic_json(payload: Box<dyn std::any::Any + Send>) -> *mut c_char {
    catch_unwind(AssertUnwindSafe(|| {
        let msg = if let Some(s) = payload.downcast_ref::<&str>() {
            format!("internal panic: {s}")
        } else if let Some(s) = payload.downcast_ref::<String>() {
            format!("internal panic: {s}")
        } else {
            "internal panic".to_string()
        };
        into_c_string(json!({ "ok": false, "error": msg }).to_string())
    }))
    .unwrap_or(std::ptr::null_mut())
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::ptr;

    unsafe fn take_json(ptr: *mut c_char) -> Value {
        assert!(!ptr.is_null());
        let text = CStr::from_ptr(ptr).to_str().expect("valid utf8").to_string();
        dotwork_compiler_string_free(ptr);
        serde_json::from_str(&text).expect("valid json")
    }

    #[test]
    fn compiler_cabi_handles_null_invalid_utf8_and_bad_json_safely() {
        unsafe {
            dotwork_compiler_string_free(ptr::null_mut());

            let c_null = take_json(dotwork_compiler_compile_json(ptr::null()));
            assert_eq!(c_null["ok"], false);
            assert!(c_null["error"].as_str().unwrap().contains("Null"));

            let bad_utf8: [u8; 3] = [0xff, 0xfe, 0x00];
            let c_utf8 = take_json(dotwork_compiler_compile_json(bad_utf8.as_ptr() as *const c_char));
            assert_eq!(c_utf8["ok"], false);

            let bad_json = CString::new("{not-json").unwrap();
            let c_bad = take_json(dotwork_compiler_compile_json(bad_json.as_ptr()));
            assert_eq!(c_bad["ok"], false);

            let chk_null = take_json(dotwork_compiler_check_json(ptr::null()));
            assert_eq!(chk_null["ok"], false);

            let insp_null = take_json(dotwork_compiler_inspect_json(ptr::null()));
            assert_eq!(insp_null["ok"], false);

            let missing = CString::new("/nonexistent/dotwork-missing-file.dotwork").unwrap();
            let insp_missing = take_json(dotwork_compiler_inspect_json(missing.as_ptr()));
            assert_eq!(insp_missing["ok"], false);
        }
    }
}
