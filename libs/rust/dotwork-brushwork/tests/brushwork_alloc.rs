//! Proves that `BrushworkEngine::step` performs **zero heap allocations per frame** across
//! steady-state playback, storyboard morphing, discrete scene switching, and interactive pointer
//! wind-wake swiping (counted with `allocation_counter::measure`, `#![forbid(unsafe_code)]`).

#![forbid(unsafe_code)]

use std::hint::black_box;

use allocation_counter::measure;
use dotwork_brushwork::brushwork::{BrushworkEngine, BRUSHWORK_INSTANCE_STRIDE_BYTES};
use serde_json::json;

#[test]
fn brushwork_step_allocates_nothing_per_frame() {
    let book = json!({
        "name": "ZeroAllocBook",
        "palette": { "ground": "#0f1522" },
        "paintings": {
            "backdrop": {
                "width": 200, "height": 150,
                "palette": ["#1c3252", "#f5d76e"],
                "x": [10, 40, 80, 120, 160, 190],
                "y": [20, 50, 75, 90, 110, 130],
                "c": [0, 1, 0, 1, 0, 1],
                "a": [0, 30, 60, 90, 120, 150],
                "w": [90, 110, 120, 100, 130, 95],
                "rl": [8, 14, 18, 12, 20, 10]
            },
            "subject": {
                "width": 120, "height": 100,
                "palette": ["#f8f3e8", "#c85a3a"],
                "parts": ["left", "right"],
                "x": [30, 55, 65, 90],
                "y": [45, 50, 50, 45],
                "c": [0, 1, 1, 0],
                "p": [0, 0, 1, 1]
            }
        },
        "entities": {
            "backdrop": {
                "brush": 0.7,
                "forms": {
                    "main": {
                        "painting": "backdrop",
                        "runs": { "by": [-1.0, 0.0], "speed": 0.02, "round": true },
                        "arrows": [{ "swirl": { "at": [0.1, -0.1], "size": 0.25 }, "speed": 0.03 }]
                    }
                }
            },
            "subject": {
                "brush": 0.85,
                "forms": {
                    "resting": {
                        "painting": "subject",
                        "swing": [
                            { "part": "left", "about": [-0.1, 0.0], "angle": 0.2, "duration": 1.4, "lag": 0.2 },
                            { "part": "right", "about": [0.1, 0.0], "angle": -0.2, "duration": 1.4, "lag": 0.2 }
                        ]
                    },
                    "gliding": {
                        "painting": "subject",
                        "arrows": [{ "path": true, "speed": 0.02 }]
                    }
                }
            }
        },
        "scenes": [
            {
                "name": "open",
                "holds": {
                    "backdrop": { "as": "main", "at": [0.0, 0.0], "size": 1.35, "depth": 0.375 },
                    "subject": { "as": "resting", "at": [0.0, 0.0], "size": 0.75, "depth": 0.0 }
                }
            },
            {
                "name": "flight",
                "ground": "#1a2436",
                "holds": {
                    "backdrop": { "as": "main", "at": [0.0, 0.0], "size": 1.35, "depth": 0.375 },
                    "subject": { "as": "gliding", "at": [0.15, -0.1], "size": 0.65, "depth": -0.1 }
                }
            }
        ]
    });

    let bytes = serde_json::to_vec(&book).expect("serialize");
    let mut eng = BrushworkEngine::from_book_json_bytes(&bytes, 1024).expect("engine");
    // Exercise active role colour remapping on the hot per-frame loop too (must allocate 0 bytes!).
    eng.set_role_override("ground", Some("#224466")).expect("role override");

    // Measure 120 frames covering: initial frame, storyboard morphing, discrete scene switch,
    // and active pointer wind-wake swiping + release decay.
    let mut last_count = 0usize;
    let allocs = measure(|| {
        for f in 0..120 {
            let t = f as f64 / 60.0;
            if f == 20 {
                eng.set_pointer(0.45, 0.5, true, true);
            } else if f > 20 && f < 60 {
                let u = (f - 20) as f64 / 40.0;
                eng.set_pointer(0.45 + u * 0.25, 0.5 - u * 0.1, true, true);
            } else if f == 60 {
                eng.set_pointer(0.7, 0.4, false, false);
            }
            let summary = if f < 80 {
                eng.step(t, 1.0 / 60.0, 1280.0, 800.0, None, Some(f as f64 / 80.0), false)
            } else {
                eng.step(t, 1.0 / 60.0, 1280.0, 800.0, Some("flight"), None, false)
            };
            last_count = summary.instance_count;
            black_box(eng.instance_bytes());
            black_box(eng.params_f32());
        }
    })
    .count_total;

    assert_eq!(allocs, 0, "120 Brushwork frames allocated {allocs} times on the heap (expected 0)");
    assert_eq!(last_count, 10);
    assert_eq!(eng.instance_bytes().len(), 10 * BRUSHWORK_INSTANCE_STRIDE_BYTES);
}
