//! C-ABI lifecycle, error safety, and zero-heap-allocation hot-path verification.

mod recipe;

use std::ffi::{CStr, CString};
use std::hint::black_box;
use std::ptr;

use allocation_counter::measure;
use dotwork_player_ffi::cabi::*;
use serde_json::Value;

#[test]
fn cabi_lifecycle_and_zero_alloc_hot_path() {
    let json_bytes = recipe::harbor_bundle().to_string().into_bytes();

    unsafe {
        // Null-pointer safety.
        assert!(dotwork_player_create_from_json(ptr::null(), 0, ptr::null()).is_null());
        let err = CStr::from_ptr(dotwork_player_last_error()).to_str().unwrap();
        assert!(!err.is_empty());

        // Preflight.
        let pre_ptr = dotwork_player_preflight_json(json_bytes.as_ptr(), json_bytes.len());
        assert!(!pre_ptr.is_null());
        let pre: Value = serde_json::from_str(CStr::from_ptr(pre_ptr).to_str().unwrap()).unwrap();
        dotwork_player_string_free(pre_ptr);
        assert_eq!(pre["playable"], true);

        // Create.
        let opts = CString::new(r#"{"allowOutsideSweet": true}"#).unwrap();
        let handle = dotwork_player_create_from_json(json_bytes.as_ptr(), json_bytes.len(), opts.as_ptr());
        assert!(!handle.is_null(), "create failed: {:?}", CStr::from_ptr(dotwork_player_last_error()));

        // Interface JSON.
        let iface_ptr = dotwork_player_interface_json(handle);
        assert!(!iface_ptr.is_null());
        let iface: Value = serde_json::from_str(CStr::from_ptr(iface_ptr).to_str().unwrap()).unwrap();
        dotwork_player_string_free(iface_ptr);
        assert!(iface["params"].is_array());

        // Set surface & open frame plan (Apple Metal alignment = 256, y_sign = -1.0).
        dotwork_player_set_surface(handle, 390.0, 844.0, 2.0, 0.2);
        let mut arena_len: usize = 0;
        let mut pass_count: usize = 0;
        let rc = dotwork_player_open_frame_plan(handle, -1.0, 256, &mut arena_len, &mut pass_count);
        assert_eq!(rc, 0, "open_frame_plan failed: {:?}", CStr::from_ptr(dotwork_player_last_error()));
        assert!(arena_len > 0);
        assert_eq!(pass_count, 2);

        // Passes JSON includes offsets after opening frame plan.
        let passes_ptr = dotwork_player_passes_json(handle);
        assert!(!passes_ptr.is_null());
        let passes: Value = serde_json::from_str(CStr::from_ptr(passes_ptr).to_str().unwrap()).unwrap();
        dotwork_player_string_free(passes_ptr);
        assert_eq!(passes["arenaLen"].as_u64(), Some(arena_len as u64));
        assert_eq!(passes["passes"].as_array().unwrap().len(), 2);
        assert!(passes["passes"][0]["frameOffset"].is_u64());
        assert!(passes["passes"][0]["paramsOffset"].is_u64());

        // Zero-allocation hot-path measurement across 100 frames!
        let mut arena = vec![0u8; arena_len];
        let mut flags = vec![DotworkPassFrameFlags::default(); pass_count];
        let mut hz: u32 = 0;

        // Warm one frame, then measure 100 frames.
        assert_eq!(
            dotwork_player_eval_frame_into(handle, arena.as_mut_ptr(), arena.len(), flags.as_mut_ptr(), flags.len(), &mut hz),
            0
        );
        let allocs = measure(|| {
            for _ in 0..100 {
                dotwork_player_advance(handle, 1.0 / 60.0);
                let code = dotwork_player_eval_frame_into(
                    handle,
                    black_box(arena.as_mut_ptr()),
                    arena.len(),
                    black_box(flags.as_mut_ptr()),
                    flags.len(),
                    &mut hz,
                );
                assert_eq!(code, 0);
            }
        })
        .count_total;
        assert_eq!(allocs, 0, "dotwork_player_eval_frame_into allocated {allocs} times over 100 frames");

        dotwork_player_destroy(handle);
    }
}

#[test]
fn cabi_negative_and_control_boundary_safety() {
    let json_bytes = recipe::harbor_bundle().to_string().into_bytes();

    unsafe {
        // Null handle & null string frees must never crash
        dotwork_player_destroy(ptr::null_mut());
        dotwork_player_string_free(ptr::null_mut());
        assert_eq!(dotwork_player_set_driver(ptr::null_mut(), ptr::null(), 0.5), -1);
        assert_eq!(dotwork_player_fire_cue(ptr::null_mut(), ptr::null()), -1);
        assert_eq!(
            dotwork_player_eval_frame_into(ptr::null_mut(), ptr::null_mut(), 0, ptr::null_mut(), 0, ptr::null_mut()),
            -1
        );

        let handle = dotwork_player_create_from_json(json_bytes.as_ptr(), json_bytes.len(), ptr::null());
        assert!(!handle.is_null());

        // Invalid UTF-8 & malformed JSON return non-zero error codes without panicking
        let bad_utf8: [u8; 3] = [0xff, 0xfe, 0x00];
        assert_ne!(
            dotwork_player_set_param_json(
                handle,
                bad_utf8.as_ptr() as *const std::ffi::c_char,
                bad_utf8.as_ptr() as *const std::ffi::c_char,
            ),
            0
        );
        let key = CString::new("density").unwrap();
        let bad_json = CString::new("{oops").unwrap();
        assert_ne!(dotwork_player_set_param_json(handle, key.as_ptr(), bad_json.as_ptr()), 0);

        // Open frame plan, then verify undersized arena & null arena return errors cleanly
        dotwork_player_set_surface(handle, 320.0, 240.0, 1.0, 0.2);
        let mut arena_len: usize = 0;
        let mut pass_count: usize = 0;
        assert_eq!(
            dotwork_player_open_frame_plan(handle, -1.0, 256, &mut arena_len, &mut pass_count),
            0
        );
        let mut tiny = [0u8; 4];
        assert_ne!(
            dotwork_player_eval_frame_into(handle, tiny.as_mut_ptr(), tiny.len(), ptr::null_mut(), 0, ptr::null_mut()),
            0
        );
        assert_eq!(
            dotwork_player_eval_frame_into(handle, ptr::null_mut(), arena_len, ptr::null_mut(), 0, ptr::null_mut()),
            -1
        );

        // Valid eval_frame_into clears prior error and succeeds
        let mut arena = vec![0u8; arena_len];
        let mut hz: u32 = 999;
        assert_eq!(
            dotwork_player_eval_frame_into(handle, arena.as_mut_ptr(), arena.len(), ptr::null_mut(), 0, &mut hz),
            0
        );
        let last_err = CStr::from_ptr(dotwork_player_last_error()).to_str().unwrap();
        assert!(last_err.is_empty(), "expected clear_last_error on success, got: {last_err}");

        dotwork_player_destroy(handle);
    }
}
