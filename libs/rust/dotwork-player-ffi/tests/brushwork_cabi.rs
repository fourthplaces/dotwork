use std::ffi::{CStr, CString};
use std::ptr;

use dotwork_player_ffi::cabi::{
    dotwork_brushwork_create_from_json, dotwork_brushwork_destroy,
    dotwork_brushwork_instances_ptr, dotwork_brushwork_params_ptr,
    dotwork_brushwork_scenes_json, dotwork_brushwork_set_pointer, dotwork_brushwork_step,
    dotwork_brushwork_total_dots, dotwork_player_string_free,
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

        let mut byte_len: usize = 0;
        let inst_ptr = dotwork_brushwork_instances_ptr(handle, &mut byte_len);
        assert!(!inst_ptr.is_null());
        assert_eq!(byte_len, 4 * 32);

        let mut float_count: usize = 0;
        let params_ptr = dotwork_brushwork_params_ptr(handle, &mut float_count);
        assert!(!params_ptr.is_null());
        assert_eq!(float_count, 8);

        // Exercise interactive pointer wake hook via C ABI (including null safety).
        dotwork_brushwork_set_pointer(handle, 0.5, 0.5, true, true);
        dotwork_brushwork_set_pointer(ptr::null_mut(), 0.5, 0.5, false, false);

        // Verify null-handle safety.
        assert_eq!(dotwork_brushwork_total_dots(ptr::null()), 0);
        dotwork_brushwork_destroy(handle);
    }
}
