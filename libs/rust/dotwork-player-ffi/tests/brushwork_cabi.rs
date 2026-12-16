use std::ffi::{CStr, CString};
use std::ptr;

use dotwork_player_ffi::cabi::{
    dotwork_brushwork_apply_preview_patch_json, dotwork_brushwork_clear_preview_patch,
    dotwork_brushwork_clear_role_overrides, dotwork_brushwork_create_from_json,
    dotwork_brushwork_destroy, dotwork_brushwork_instance_stride_bytes,
    dotwork_brushwork_instances_ptr, dotwork_brushwork_params_f32_count,
    dotwork_brushwork_params_ptr, dotwork_brushwork_pick_entity, dotwork_brushwork_scenes_json,
    dotwork_brushwork_set_pointer, dotwork_brushwork_set_role_override,
    dotwork_brushwork_set_transition, dotwork_brushwork_step, dotwork_brushwork_step_between,
    dotwork_brushwork_total_dots, dotwork_brushwork_transition_duration, dotwork_player_string_free,
};

#[test]
fn brushwork_cabi_roundtrips_instances_and_params_from_single_source_rust_engine() {
    let book_json = r##"{
        "palette": { "ground": "#101824" },
        "paintings": {
            "boat": {
                "width": 100,
                "height": 80,
                "palette": ["#f5e9d4", "#5aa2c8"],
                "x": [20, 50, 80, 35],
                "y": [25, 40, 55, 60],
                "c": [0, 1, 0, 1],
                "a": [15, 45, 90, 135],
                "w": [80, 100, 120, 90],
                "rl": [10, 18, 22, 14]
            }
        },
        "entities": {
            "boat": {
                "density": 1.0,
                "brush": 0.65,
                "forms": {
                    "main": { "painting": "boat" }
                }
            }
        },
        "scenes": [
            {
                "name": "boat",
                "holds": {
                    "boat": { "as": "main", "at": [0.0, 0.0], "size": 0.8, "depth": 0.1, "alpha": 1.0 }
                }
            },
            {
                "name": "horizon",
                "ground": "#1c2838",
                "holds": {
                    "boat": { "as": "main", "at": [0.2, -0.05], "size": 0.7, "depth": 0.1, "alpha": 0.9 }
                }
            }
        ]
    }"##;

    unsafe {
        let handle = dotwork_brushwork_create_from_json(book_json.as_ptr(), book_json.len(), 1024);
        assert!(!handle.is_null(), "brushwork handle should be created");

        assert_eq!(dotwork_brushwork_total_dots(handle), 4);

        let scenes_ptr = dotwork_brushwork_scenes_json(handle);
        assert!(!scenes_ptr.is_null());
        let scenes_str = CStr::from_ptr(scenes_ptr).to_str().unwrap().to_string();
        dotwork_player_string_free(scenes_ptr);
        assert_eq!(scenes_str, r#"["boat","horizon"]"#);

        let mut inst_count: usize = 0;
        let mut scene_idx: usize = 99;
        let scene_c = CString::new("boat").unwrap();
        let rc = dotwork_brushwork_step(
            handle,
            0.5,
            1.0 / 60.0,
            1280.0,
            800.0,
            scene_c.as_ptr(),
            true,
            0.75,
            false,
            &mut inst_count,
            &mut scene_idx,
        );
        assert_eq!(rc, 0);
        assert_eq!(inst_count, 4);
        assert_eq!(scene_idx, 1);

        let stride = dotwork_brushwork_instance_stride_bytes();
        assert_eq!(stride, 48);
        let mut byte_len: usize = 0;
        let inst_ptr = dotwork_brushwork_instances_ptr(handle, &mut byte_len);
        assert!(!inst_ptr.is_null());
        assert_eq!(byte_len, 4 * stride);

        let expected_params = dotwork_brushwork_params_f32_count();
        assert_eq!(expected_params, 24);
        let mut float_count: usize = 0;
        let params_ptr = dotwork_brushwork_params_ptr(handle, &mut float_count);
        assert!(!params_ptr.is_null());
        assert_eq!(float_count, expected_params);

        // Exercise canonical C-ABI parity additions (transition, step_between, pick_entity).
        let mode_c = CString::new("wind").unwrap();
        assert!(dotwork_brushwork_set_transition(handle, mode_c.as_ptr(), 1.0, 0.3, 42));
        let authored_c = CString::new("paperclip").unwrap();
        assert!(dotwork_brushwork_set_transition(handle, authored_c.as_ptr(), 1.0, 0.3, 42));
        assert!(dotwork_brushwork_transition_duration(handle, 0, 1) > 0.0);
        let mut between_scene: usize = 99;
        let rc_between = dotwork_brushwork_step_between(
            handle,
            0.7,
            1.0 / 60.0,
            1280.0,
            800.0,
            0,
            1,
            0.5,
            false,
            &mut inst_count,
            &mut between_scene,
        );
        assert_eq!(rc_between, 0);
        assert_eq!(inst_count, 4);
        let hit_idx = dotwork_brushwork_pick_entity(handle, 640.0, 400.0, 200.0);
        assert!(hit_idx >= -1);

        // Exercise interactive pointer wake & role colour override hooks via C ABI (including null safety).
        dotwork_brushwork_set_pointer(handle, 0.5, 0.5, true, true);
        dotwork_brushwork_set_pointer(ptr::null_mut(), 0.5, 0.5, false, false);
        let role_c = CString::new("ground").unwrap();
        let hex_c = CString::new("#22cc88").unwrap();
        let bad_hex_c = CString::new("not-a-hex").unwrap();
        assert!(dotwork_brushwork_set_role_override(handle, role_c.as_ptr(), hex_c.as_ptr()));
        assert!(!dotwork_brushwork_set_role_override(handle, role_c.as_ptr(), bad_hex_c.as_ptr()));
        assert!(dotwork_brushwork_set_role_override(handle, role_c.as_ptr(), ptr::null()));
        assert!(!dotwork_brushwork_set_role_override(ptr::null_mut(), role_c.as_ptr(), hex_c.as_ptr()));
        dotwork_brushwork_clear_role_overrides(handle);
        dotwork_brushwork_clear_role_overrides(ptr::null_mut());

        // Exercise transactional preview patch JSON C-ABI (look override + invalid rejection + clear).
        let valid_patch = br#"{"replace":false,"look":{"glow":0.85}}"#;
        assert!(dotwork_brushwork_apply_preview_patch_json(
            handle,
            valid_patch.as_ptr(),
            valid_patch.len()
        ));
        let invalid_patch = br#"{"unknownKey":true}"#;
        assert!(!dotwork_brushwork_apply_preview_patch_json(
            handle,
            invalid_patch.as_ptr(),
            invalid_patch.len()
        ));
        assert!(!dotwork_brushwork_apply_preview_patch_json(
            ptr::null_mut(),
            valid_patch.as_ptr(),
            valid_patch.len()
        ));
        dotwork_brushwork_clear_preview_patch(handle);
        dotwork_brushwork_clear_preview_patch(ptr::null_mut());

        // Verify null-handle safety.
        assert_eq!(dotwork_brushwork_total_dots(ptr::null()), 0);
        dotwork_brushwork_destroy(handle);
    }
}

/// The checked-in C header that Apple/Android hosts compile against.
const FFI_HEADER: &str = include_str!("../include/dotwork_player_ffi.h");

/// Field list `(c_type, name)` of `typedef struct <name> { ... } <name>;` in [`FFI_HEADER`].
fn header_struct_fields(struct_name: &str) -> Vec<(String, String)> {
    let open = format!("typedef struct {struct_name} {{");
    let start = FFI_HEADER
        .find(&open)
        .unwrap_or_else(|| panic!("header declares `{open}`"))
        + open.len();
    let body_len = FFI_HEADER[start..]
        .find('}')
        .expect("struct body closes");
    let close = format!("}} {struct_name};");
    assert!(
        FFI_HEADER[start + body_len..].starts_with(&close),
        "header closes the typedef with `{close}`"
    );
    FFI_HEADER[start..start + body_len]
        .split(';')
        .map(str::trim)
        .filter(|decl| !decl.is_empty())
        .map(|decl| {
            let (ty, name) = decl.rsplit_once(char::is_whitespace).expect("`type name;` field");
            (ty.trim().to_string(), name.trim().to_string())
        })
        .collect()
}

#[test]
fn brushwork_entity_range_layout_matches_c_header() {
    use dotwork_brushwork::brushwork::BrushworkEntityRange;
    use std::mem::{align_of, offset_of, size_of};

    // Header side: exactly three uint32_t fields, in this order.
    let fields = header_struct_fields("DotworkBrushworkEntityRange");
    let expected: Vec<(String, String)> = [
        ("uint32_t", "entity_index"),
        ("uint32_t", "first"),
        ("uint32_t", "count"),
    ]
    .iter()
    .map(|(t, n)| (t.to_string(), n.to_string()))
    .collect();
    assert_eq!(fields, expected, "DotworkBrushworkEntityRange header fields drifted");

    // Rust side: C layout of three u32 (size 12, align 4, offsets 0/4/8), so the pointer
    // returned by `dotwork_brushwork_entity_ranges_ptr` can be read as the header struct.
    assert_eq!(size_of::<BrushworkEntityRange>(), 3 * size_of::<u32>());
    assert_eq!(align_of::<BrushworkEntityRange>(), align_of::<u32>());
    assert_eq!(offset_of!(BrushworkEntityRange, entity_index), 0);
    assert_eq!(offset_of!(BrushworkEntityRange, first), 4);
    assert_eq!(offset_of!(BrushworkEntityRange, count), 8);
}

#[test]
fn brushwork_entity_ranges_ptr_reads_back_as_header_layout() {
    use dotwork_player_ffi::cabi::dotwork_brushwork_entity_ranges_ptr;

    let book_json = r##"{
        "paintings": {
            "boat": {
                "width": 100, "height": 80, "palette": ["#f5e9d4", "#5aa2c8"],
                "x": [20, 50, 80, 35], "y": [25, 40, 55, 60], "c": [0, 1, 0, 1],
                "a": [15, 45, 90, 135], "w": [80, 100, 120, 90], "rl": [10, 18, 22, 14]
            }
        },
        "entities": {
            "boat": { "density": 1.0, "forms": { "main": { "painting": "boat" } } },
            "sail": { "density": 1.0, "forms": { "main": { "painting": "boat" } } }
        },
        "scenes": [
            { "name": "boat", "holds": {
                "boat": { "as": "main", "at": [-0.3, 0.0], "size": 0.5, "depth": 0.6, "alpha": 1.0 },
                "sail": { "as": "main", "at": [0.3, 0.0], "size": 0.5, "depth": 0.1, "alpha": 1.0 }
            } }
        ]
    }"##;

    unsafe {
        let handle = dotwork_brushwork_create_from_json(book_json.as_ptr(), book_json.len(), 1024);
        assert!(!handle.is_null());
        let mut inst_count: usize = 0;
        let mut scene_idx: usize = 0;
        let scene_c = CString::new("boat").unwrap();
        let rc = dotwork_brushwork_step(
            handle,
            0.5,
            1.0 / 60.0,
            1280.0,
            800.0,
            scene_c.as_ptr(),
            true,
            0.75,
            false,
            &mut inst_count,
            &mut scene_idx,
        );
        assert_eq!(rc, 0);
        assert!(inst_count > 0);

        let mut range_count: usize = 0;
        let ranges_ptr = dotwork_brushwork_entity_ranges_ptr(handle, &mut range_count);
        assert!(!ranges_ptr.is_null());
        assert!(range_count >= 1);

        // Read the slice exactly the way a C host does: as packed little-endian uint32 triples
        // with a 12-byte stride, independent of the Rust type.
        let bytes = std::slice::from_raw_parts(ranges_ptr.cast::<u8>(), range_count * 12);
        let word = |i: usize| u32::from_ne_bytes(bytes[i * 4..i * 4 + 4].try_into().unwrap());
        let mut covered = 0usize;
        for r in 0..range_count {
            let (entity, first, count) = (word(r * 3), word(r * 3 + 1), word(r * 3 + 2));
            assert!(entity < 2, "entity index {entity} out of range");
            assert!(count > 0);
            assert!((first + count) as usize <= inst_count);
            covered += count as usize;
            let rust = *ranges_ptr.add(r);
            assert_eq!((rust.entity_index, rust.first, rust.count), (entity, first, count));
        }
        assert!(covered <= inst_count);

        // Null handle reports zero ranges.
        let mut null_count: usize = 7;
        assert!(dotwork_brushwork_entity_ranges_ptr(ptr::null(), &mut null_count).is_null());
        assert_eq!(null_count, 0);

        dotwork_brushwork_destroy(handle);
    }
}
