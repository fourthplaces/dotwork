//! Unit tests for the canonical Rust Brushwork runtime engine.

use serde_json::{Map, Value};

use super::*;

#[test]
fn brushwork_engine_decodes_morphs_and_packs_32_byte_instances_deterministically() {
    let book = serde_json::json!({
        "name": "GenericUnit",
        "palette": { "ground": "#0e121c" },
        "paintings": {
            "subject_a": {
                "width": 100, "height": 100,
                "palette": ["#e8c47a", "#c85a3a"],
                "x": [40, 50, 60], "y": [40, 50, 60],
                "c": [0, 1, 0], "p": [0, 0, 0], "a": [15, 45, 75], "w": [120, 140, 160], "rl": [10, 14, 18]
            },
            "subject_b": {
                "width": 100, "height": 100,
                "palette": ["#f6f1e6"],
                "x": [30, 70], "y": [25, 25],
                "c": [0, 0], "p": [0, 0], "a": [0, 90], "w": [130, 130], "rl": [12, 12]
            }
        },
        "entities": {
            "alpha": { "brush": 0.8, "forms": { "main": { "painting": "subject_a" } } },
            "beta": { "brush": 0.8, "forms": { "lifting": { "painting": "subject_b" } } }
        },
        "scenes": [
            { "name": "first", "holds": { "alpha": { "as": "main", "at": [0.0, 0.0], "size": 0.7 } } },
            { "name": "second", "holds": { "beta": { "as": "lifting", "at": [0.0, 0.0], "size": 0.7 } } }
        ]
    });
    let bytes = serde_json::to_vec(&book).unwrap();
    let mut eng = BrushworkEngine::from_book_json_bytes(&bytes, 1024).unwrap();
    assert_eq!(eng.scene_names(), vec!["first", "second"]);
    assert_eq!(eng.total_painting_dots(), 5);

    let s0 = eng.step(0.0, 1.0 / 60.0, 640.0, 480.0, None, Some(0.0), false);
    assert_eq!(s0.scene_index, 0);
    assert_eq!(s0.instance_count, 3);
    assert_eq!(eng.instance_bytes().len(), 3 * BRUSHWORK_INSTANCE_STRIDE_BYTES);

    let smid = eng.step(0.5, 1.0 / 60.0, 640.0, 480.0, None, Some(0.5), false);
    assert_eq!(smid.instance_count, 5);

    let s1 = eng.step(1.0, 1.0 / 60.0, 640.0, 480.0, None, Some(1.0), false);
    assert_eq!(s1.scene_index, 1);
    assert_eq!(s1.instance_count, 2);
    assert_eq!(eng.active_scene_name(), "second");
}

#[test]
fn pointer_wind_wake_parts_nearby_strokes_and_decays_cleanly() {
    let book = serde_json::json!({
        "name": "WakeUnit",
        "paintings": {
            "field": {
                "width": 100, "height": 100,
                "palette": ["#ffffff"],
                "x": [52, 95], "y": [50, 95],
                "c": [0, 0]
            }
        },
        "entities": {
            "field": { "brush": 0.6, "forms": { "main": { "painting": "field" } } }
        },
        "scenes": [
            { "name": "s", "holds": { "field": { "as": "main", "at": [0.0, 0.0], "size": 1.0 } } }
        ]
    });
    let bytes = serde_json::to_vec(&book).unwrap();
    let mut eng = BrushworkEngine::from_book_json_bytes(&bytes, 1024).unwrap();

    let read_p1 = |buf: &[u8], idx: usize| -> (f32, f32) {
        let off = idx * BRUSHWORK_INSTANCE_STRIDE_BYTES;
        let x = f32::from_le_bytes(buf[off + 8..off + 12].try_into().unwrap());
        let y = f32::from_le_bytes(buf[off + 12..off + 16].try_into().unwrap());
        (x, y)
    };

    eng.step(0.0, 1.0 / 60.0, 640.0, 480.0, None, Some(0.0), false);
    let rest_near = read_p1(eng.instance_bytes(), 0);
    let rest_far = read_p1(eng.instance_bytes(), 1);

    eng.set_pointer(0.5, 0.5, true, true);
    for f in 1..=10 {
        eng.step(f as f64 / 60.0, 1.0 / 60.0, 640.0, 480.0, None, Some(0.0), false);
    }
    let pushed_near = read_p1(eng.instance_bytes(), 0);
    let pushed_far = read_p1(eng.instance_bytes(), 1);

    let near_delta = (pushed_near.0 - rest_near.0).hypot(pushed_near.1 - rest_near.1);
    let far_delta = (pushed_far.0 - rest_far.0).hypot(pushed_far.1 - rest_far.1);
    assert!(near_delta > 8.0, "nearby stroke should part significantly (delta={near_delta})");
    assert!(far_delta < 0.01, "distant stroke should stay untouched (delta={far_delta})");

    eng.set_pointer(0.5, 0.5, false, false);
    for f in 11..=180 {
        eng.step(f as f64 / 60.0, 1.0 / 60.0, 640.0, 480.0, None, Some(0.0), false);
    }
    let settled_near = read_p1(eng.instance_bytes(), 0);
    let settled_delta = (settled_near.0 - rest_near.0).hypot(settled_near.1 - rest_near.1);
    assert!(settled_delta < 0.5, "stroke should settle back to rest after release (delta={settled_delta})");
}

#[test]
fn painting_per_dot_scale_and_opacity_multiply_radius_and_alpha_like_web() {
    // Dot 0: s=2, o=0.5. Dot 1: bad entries (default 1). Dot 2: out of range (clamped).
    // Dot 3: arrays too short (default 1). `bare` is a control painting with no `s`/`o`.
    let book = serde_json::json!({
        "name": "ScaleOpacityUnit",
        "paintings": {
            "field": {
                "width": 100, "height": 100, "palette": ["#ffffff"],
                "x": [10, 30, 50, 70], "y": [50, 50, 50, 50],
                "s": [2.0, "x", -3.0], "o": [0.5, null, 7.0]
            },
            "bare": { "width": 100, "height": 100, "palette": ["#ffffff"], "x": [90], "y": [50] }
        },
        "entities": {
            "field": { "brush": 0.6, "forms": { "main": { "painting": "field" } } },
            "bare": { "brush": 0.6, "forms": { "main": { "painting": "bare" } } }
        },
        "scenes": [ { "name": "s", "holds": {
            "field": { "as": "main", "at": [0.0, 0.0], "size": 1.0 },
            "bare": { "as": "main", "at": [0.0, 0.0], "size": 1.0 }
        } } ]
    });
    let bytes = serde_json::to_vec(&book).unwrap();
    let mut eng = BrushworkEngine::from_book_json_bytes(&bytes, 1024).unwrap();
    assert_eq!(eng.paintings.iter().find(|p| p.count == 4).unwrap().a, vec![116, 232, 232, 232]);
    assert_eq!(eng.paintings.iter().find(|p| p.count == 1).unwrap().a, vec![232]);

    eng.step(0.0, 1.0 / 60.0, 640.0, 480.0, None, Some(0.0), false);
    let buf = eng.instance_bytes();
    assert_eq!(buf.len(), 5 * BRUSHWORK_INSTANCE_STRIDE_BYTES);
    // (radius, alpha byte, x) of every packed instance, left to right.
    let mut dots: Vec<(f32, u8, f32)> = buf
        .chunks_exact(BRUSHWORK_INSTANCE_STRIDE_BYTES)
        .map(|c| {
            let f = |o: usize| f32::from_le_bytes(c[o..o + 4].try_into().unwrap());
            (f(16), c[27], f(8))
        })
        .collect();
    dots.sort_by(|a, b| a.2.total_cmp(&b.2));
    let (base_r, base_a, _) = dots[4]; // the bare control dot (rightmost)
    assert_eq!(base_a, 232, "unsaid `o` keeps the legacy alpha");
    assert!(base_r > 0.0);
    assert_eq!(dots[0].0.to_bits(), (base_r * 2.0).to_bits(), "s=2 doubles the radius");
    assert_eq!(dots[0].1, 116, "o=0.5 halves the alpha");
    assert_eq!(dots[1].0.to_bits(), base_r.to_bits(), "bad `s` is 1");
    assert_eq!(dots[1].1, 232, "null `o` is 1");
    assert_eq!(dots[2].0, 0.0, "negative `s` clamps to 0");
    assert_eq!(dots[2].1, 232, "`o` > 1 clamps to 1");
    assert_eq!(dots[3].0.to_bits(), base_r.to_bits(), "short `s` is 1");
    assert_eq!(dots[3].1, 232, "short `o` is 1");
}

#[test]
fn entity_bounds_track_moving_entities_and_overrides_are_strictly_reversible() {
    let book = serde_json::json!({
        "name": "AuthoringProof",
        "paintings": {
            "bird": {
                "width": 100, "height": 100,
                "palette": ["#ffffff"],
                "x": [40, 60], "y": [40, 60],
                "c": [0, 0]
            }
        },
        "entities": {
            "gull": {
                "brush": 0.5,
                "forms": {
                    "glide": {
                        "painting": "bird",
                        "runs": { "by": [1.0, 0.0], "speed": 0.25, "round": true }
                    }
                }
            }
        },
        "scenes": [
            {
                "name": "flight",
                "holds": {
                    "gull": { "as": "glide", "at": [0.0, 0.0], "size": 0.5 }
                }
            }
        ]
    });
    let bytes = serde_json::to_vec(&book).unwrap();
    let mut eng = BrushworkEngine::from_book_json_bytes(&bytes, 256).unwrap();

    assert_eq!(eng.entity_ids(), vec!["gull"]);
    eng.step(0.0, 1.0 / 60.0, 640.0, 480.0, None, Some(0.0), false);
    let base_bounds = eng.entity_bounds()[0];
    let base_bytes = eng.instance_bytes().to_vec();
    assert_eq!(base_bounds.visible, 1);
    assert!(base_bounds.max_x > base_bounds.min_x);
    assert!(base_bounds.max_y > base_bounds.min_y);

    // Moving entity bounds shift across time
    eng.step(1.0, 1.0 / 60.0, 640.0, 480.0, None, Some(0.0), false);
    let moved_bounds = eng.entity_bounds()[0];
    assert!(
        (moved_bounds.min_x - base_bounds.min_x).abs() > 5.0,
        "moving gull bounds should shift over 1s ({:?} -> {:?})",
        base_bounds,
        moved_bounds
    );

    // Apply temporary authoring override at t=0: shift & double scale
    eng.step(0.0, 1.0 / 60.0, 640.0, 480.0, None, Some(0.0), false);
    let baseline_at_t0 = eng.instance_bytes().to_vec();
    let base_bounds_t0 = eng.entity_bounds()[0];
    assert!(eng.set_entity_override(0, 2.0, 0.75, 0.15, -0.1));
    eng.step(0.0, 1.0 / 60.0, 640.0, 480.0, None, Some(0.0), false);
    let edited_bounds = eng.entity_bounds()[0];
    let base_w = base_bounds_t0.max_x - base_bounds_t0.min_x;
    let edited_w = edited_bounds.max_x - edited_bounds.min_x;
    assert!(edited_w > base_w * 1.4, "scale_mul=2.0 should noticeably expand bounds ({base_w} -> {edited_w})");
    assert!(edited_bounds.min_x > base_bounds_t0.min_x, "positive offset_x should shift bounds right");
    assert_ne!(eng.instance_bytes(), baseline_at_t0.as_slice());

    // Clear override and re-evaluate at the exact same timestamp -> exact bounds & instances restored
    assert!(eng.clear_entity_override(0));
    eng.step(0.0, 1.0 / 60.0, 640.0, 480.0, None, Some(0.0), false);
    eng.step(0.0, 1.0 / 60.0, 640.0, 480.0, None, Some(0.0), false);
    assert_eq!(eng.entity_bounds()[0], base_bounds_t0);
    assert_eq!(eng.instance_bytes(), base_bytes.as_slice());
}

// ---- Bones (web `shape-at.js` "BONES" parity) ----

/// One entity whose painting (100×100, so a dot at painting units `(x, y)` is painted at
/// `((x + 0.5)·100, (y + 0.5)·100)`) has the given parts, held at the centre.
fn bone_book(parts: &[&str], rest: &[[f64; 2]], ps: Value, swing: Value, size: f64, depth: f64) -> BrushworkEngine {
    let xs: Vec<f64> = rest.iter().map(|p| (p[0] + 0.5) * 100.0).collect();
    let ys: Vec<f64> = rest.iter().map(|p| (p[1] + 0.5) * 100.0).collect();
    let book = serde_json::json!({
        "paintings": { "limb_paint": {
            "width": 100, "height": 100, "palette": ["#ffffff"],
            "parts": parts, "x": xs, "y": ys, "p": ps
        } },
        "entities": { "thing": { "brush": 0.5, "forms": { "main": { "painting": "limb_paint", "swing": swing } } } },
        "scenes": [ { "name": "s", "holds": { "thing": { "as": "main", "at": [0.0, 0.0], "size": size, "depth": depth } } } ]
    });
    BrushworkEngine::from_book_value(&book, 1024).unwrap()
}

/// Steps at `moment` (640×480: unit 640, centre 320×240) and reads every dot back in painting
/// units (across, down) with its instance depth.
fn dots_at(eng: &mut BrushworkEngine, moment: f64, size: f32) -> Vec<[f32; 3]> {
    eng.step(moment, 1.0 / 60.0, 640.0, 480.0, None, Some(0.0), false);
    eng.instance_bytes()
        .chunks_exact(BRUSHWORK_INSTANCE_STRIDE_BYTES)
        .map(|c| {
            let f = |o: usize| f32::from_le_bytes(c[o..o + 4].try_into().unwrap());
            [(f(8) - 320.0) / (640.0 * size), (f(12) - 240.0) / (640.0 * size), f(20)]
        })
        .collect()
}

/// Web `bonesAt` angle of one joint: `set + angle·sin(round + power·sin(round))`.
fn web_angle(set: f64, angle: f64, pace: f64, late: f64, power: f64, m: f64) -> f64 {
    let turn = pace * m - late;
    let round = TAU * (turn - turn.floor());
    set + angle * (round + power * round.sin()).sin()
}

/// A planar turn on the painting.
fn rot(p: [f64; 2], c: [f64; 2], a: f64) -> [f64; 2] {
    let (s, k) = a.sin_cos();
    let (ex, ey) = (p[0] - c[0], p[1] - c[1]);
    [c[0] + ex * k - ey * s, c[1] + ex * s + ey * k]
}

/// A turn about a vertical hinge (axis `[0, 1, 0]`), in the (across, deep) plane.
fn rot_xz(p: [f64; 2], c: [f64; 2], a: f64) -> [f64; 2] {
    let (s, k) = a.sin_cos();
    let (ex, ez) = (p[0] - c[0], p[1] - c[1]);
    [c[0] + ex * k + ez * s, c[1] + ez * k - ex * s]
}

fn assert_dot(got: [f32; 3], want: [f64; 3], what: &str) {
    for (axis, (g, w)) in got.iter().zip(want).enumerate() {
        assert!(
            (f64::from(*g) - w).abs() < 2e-4,
            "{what}: axis {axis} got {got:?}, want {want:?}"
        );
    }
}

#[test]
fn bone_chain_anchored_limb_bends_joint_by_joint_with_set_late_and_soft() {
    // A tree limb / character arm on its painting: rooted at its foot, elbow and wrist above.
    let swing = serde_json::json!([{
        "part": "limb", "about": [0.0, 0.3], "angle": 0.3, "set": 0.1, "duration": 1.0, "power": 0.2,
        "joints": [
            { "about": [0.0, 0.1], "angle": 0.4, "late": 0.25, "soft": 0.04 },
            { "about": [0.0, -0.1], "angle": 0.5, "set": -0.05, "late": 0.5, "soft": 0.04 }
        ]
    }]);
    // root anchor, short of the elbow, beside the elbow (half its bend), past the wrist, another part
    let rest = [[0.0, 0.3], [0.0, 0.25], [0.05, 0.1], [0.0, -0.2], [0.2, 0.1]];
    let mut eng = bone_book(&["body", "limb"], &rest, serde_json::json!([1, 1, 1, 1, 0]), swing, 1.0, 0.2);
    let depth = f64::from(0.2_f32);

    for m in [0.0, 0.3, 0.5, 1.7] {
        let got = dots_at(&mut eng, m, 1.0);
        let pace = 0.5; // 1 / (2 · duration)
        let a0 = web_angle(0.1, 0.3, pace, 0.0, 0.2, m);
        let a1 = web_angle(0.0, 0.4, pace, 0.25, 0.2, m);
        let a2 = web_angle(-0.05, 0.5, pace, 0.5, 0.2, m);
        let (j0, j1, j2) = ([0.0, 0.3], [0.0, 0.1], [0.0, -0.1]);
        let j1_now = rot(j1, j0, a0);
        let j2_now = rot(rot(j2, j0, a0), j1_now, a1);
        let want = [
            j0,
            rot(rest[1], j0, a0),
            rot(rot(rest[2], j0, a0), j1_now, 0.5 * a1),
            rot(rot(rot(rest[3], j0, a0), j1_now, a1), j2_now, a2),
            rest[4],
        ];
        for (k, w) in want.iter().enumerate() {
            // on its painting: nothing leaves it, so every dot keeps the hold's depth
            assert_dot(got[k], [w[0], w[1], depth], &format!("m={m} dot {k}"));
        }
        // a limb, not a plate: the tip is not where one stiff turn would carry it
        let stiff = rot(rest[3], j0, a0);
        let bend = (f64::from(got[3][0]) - stiff[0]).hypot(f64::from(got[3][1]) - stiff[1]);
        assert!(bend > 0.005, "m={m}: tip should bend past the stiff plate (by {bend})");
    }

    // `set`: at m = 0 the root's round is 0, so the limb rests turned by exactly `set`.
    let got = dots_at(&mut eng, 0.0, 1.0);
    let (ex, ey) = (f64::from(got[1][0]), f64::from(got[1][1]) - 0.3);
    assert!((ex.atan2(-ey) - 0.1).abs() < 1e-3, "rest turn should be set=0.1, got {}", ex.atan2(-ey));
}

#[test]
fn vertical_wing_hinge_swings_out_of_the_painting_and_folds_late_at_the_elbow() {
    let a = std::f64::consts::FRAC_PI_2;
    let swing = serde_json::json!([
        { "part": "rightWing", "about": [0.0, 0.0], "hinge": [0, 1], "angle": a, "duration": 0.5,
          "joints": [{ "about": [0.2, 0.0], "angle": 0.6, "late": 0.2, "soft": 0.05 }] },
        // (a hinge is a direction: [0, 2] is the same vertical line)
        { "part": "leftWing", "about": [0.0, 0.0], "hinge": [0, 2], "angle": -a, "duration": 0.5 }
    ]);
    // body, right inner, right tip (past the elbow), on the hinge line, left inner
    let rest = [[0.0, -0.1], [0.1, 0.05], [0.35, 0.02], [0.0, 0.1], [-0.1, 0.05]];
    let ps = serde_json::json!([0, 2, 2, 2, 1]);
    let mut eng = bone_book(&["body", "leftWing", "rightWing"], &rest, ps, swing, 0.5, 0.3);
    let (size, depth) = (0.5, f64::from(0.3_f32));

    for m in [0.0, 0.125, 0.25, 0.6, 0.75] {
        let got = dots_at(&mut eng, m, size as f32);
        let a0 = web_angle(0.0, a, 1.0, 0.0, 0.0, m);
        let a1 = web_angle(0.0, 0.6, 1.0, 0.2, 0.0, m);
        let inner = rot_xz([0.1, 0.0], [0.0, 0.0], a0);
        let elbow = rot_xz([0.2, 0.0], [0.0, 0.0], a0);
        let tip = rot_xz(rot_xz([0.35, 0.0], [0.0, 0.0], a0), elbow, a1);
        let left = rot_xz([-0.1, 0.0], [0.0, 0.0], -a0);
        let want = [
            [0.0, -0.1, depth],
            [inner[0], 0.05, depth + inner[1] * size],
            [tip[0], 0.02, depth + tip[1] * size],
            [0.0, 0.1, depth],
            [left[0], 0.05, depth + left[1] * size],
        ];
        for (k, w) in want.iter().enumerate() {
            assert_dot(got[k], *w, &format!("m={m} dot {k}"));
        }
        // mirrored wings fold to the same side of the painting
        assert!((got[1][0] + got[4][0]).abs() < 1e-4 && (got[1][2] - got[4][2]).abs() < 1e-5);
    }

    // edge-on at the top of the beat: it narrows to nothing, and is seen again the other side
    let up = dots_at(&mut eng, 0.25, size as f32);
    assert!(up[1][0].abs() < 1e-4 && up[1][2] < 0.3 - 0.04, "edge-on toward: {:?}", up[1]);
    let down = dots_at(&mut eng, 0.75, size as f32);
    assert!(down[1][0].abs() < 1e-4 && down[1][2] > 0.3 + 0.04, "edge-on away: {:?}", down[1]);
}

#[test]
fn planar_legacy_swings_keep_their_exact_turn_and_depth() {
    let swing = serde_json::json!([
        { "part": "limb", "about": [0.0, 0.2], "angle": 0.3, "duration": 1.5, "phase": 0.4, "lag": 0.5 },
        { "about": [0.05, 0.0], "angle": 0.1, "duration": 3.0, "phase": 0.2 }
    ]);
    let rest = [[0.0, -0.1], [0.15, 0.05], [0.2, 0.1]];
    let mut eng = bone_book(&["body", "limb"], &rest, serde_json::json!([1, 1, 0]), swing, 0.8, 0.1);
    let swings = &eng.entities[0].forms[0].swings;
    assert_eq!(swings.len(), 2);
    assert!(swings.iter().all(|s| s.chain.is_none()), "no hinge/joints/set: no bones");

    for m in [0.0_f64, 0.4, 2.3] {
        let got = dots_at(&mut eng, m, 0.8);
        let t = m as f32;
        let turn = |x: f32, y: f32, ax: f32, ay: f32, ang: f32| {
            let (dx, dy) = (x - ax, y - ay);
            (ax + dx * ang.cos() - dy * ang.sin(), ay + dx * ang.sin() + dy * ang.cos())
        };
        let whole = (t * (2.0 * PI / 3.0) + 0.2).sin() * 0.1;
        for (k, p) in rest.iter().enumerate() {
            let (mut x, mut y) = (p[0] as f32, p[1] as f32);
            if k < 2 {
                let dist = x.hypot(y - 0.2);
                let ang = (t * (2.0 * PI / 1.5) + 0.4 - dist * 0.5 * 4.0).sin() * 0.3;
                (x, y) = turn(x, y, 0.0, 0.2, ang);
            }
            (x, y) = turn(x, y, 0.05, 0.0, whole);
            assert!((got[k][0] - x).abs() < 1e-4 && (got[k][1] - y).abs() < 1e-4, "m={m} dot {k}: {:?} vs {x},{y}", got[k]);
            assert_eq!(got[k][2].to_bits(), 0.1_f32.to_bits(), "planar depth is the hold's, bit for bit");
        }
    }
}

#[test]
fn invalid_parts_and_broken_bones_leave_the_swing_out_and_never_turn_the_whole_entity() {
    let swing = serde_json::json!([
        { "part": "tail", "about": [0.0, 0.0], "angle": 1.0, "duration": 1.0 },
        { "part": 1, "about": [0.0, 0.0], "angle": 1.0, "duration": 1.0 },
        { "about": [0.0, 0.0], "hinge": [0, 1], "angle": 1.0, "duration": 1.0 },
        { "part": "limb", "about": [0.0, 0.0], "hinge": [0, 0], "angle": 1.0, "duration": 1.0 },
        { "part": "limb", "about": [0.0, 0.0], "hinge": [0, 1], "lag": 0.2, "angle": 1.0, "duration": 1.0 },
        { "part": "limb", "about": [0.0, 0.0], "hinge": [0, 1], "angle": 1.0, "duration": 0.0 },
        { "part": "limb", "about": [0.0, 0.0], "hinge": [0, 1], "angle": 1.0, "duration": 1.0, "power": 1.0 },
        { "part": "limb", "about": [0.0], "set": 0.2, "angle": 1.0, "duration": 1.0 },
        { "part": "limb", "about": [0.0, 0.0], "set": "x", "angle": 1.0, "duration": 1.0 },
        { "part": "limb", "about": [0.0, 0.0], "angle": 1.0, "duration": 1.0, "joints": [
            { "about": [0.0, 0.1], "angle": 0.2 }, { "about": [0.0, 0.2], "angle": 0.2 }, { "about": [0.0, 0.3], "angle": 0.2 }
        ] },
        { "part": "limb", "about": [0.0, 0.0], "angle": 1.0, "duration": 1.0,
          "joints": [{ "about": [0.0, 0.1], "angle": 0.2, "soft": 0.0 }] },
        { "part": "limb", "about": [0.0, 0.0], "angle": 1.0, "duration": 1.0, "joints": [{ "about": [0.0, 0.1] }] },
        // the one valid swing: a single joint object (web `listOf`), soft by default
        { "part": "limb", "about": [0.0, 0.0], "angle": 0.4, "duration": 1.0,
          "joints": { "about": [0.0, -0.1], "angle": 0.2 } }
    ]);
    // body, limb (its part said as 1.0), a dot of no real part (70000), a dot with no part said
    let rest = [[0.2, 0.2], [0.0, -0.2], [0.25, -0.2], [-0.2, 0.2]];
    let mut eng = bone_book(&["body", "limb"], &rest, serde_json::json!([0, 1.0, 70000]), swing, 1.0, 0.0);

    let swings = &eng.entities[0].forms[0].swings;
    assert_eq!(swings.len(), 1, "every invalid swing is left out");
    let chain = swings[0].chain.as_ref().expect("the valid swing has bones");
    assert_eq!((swings[0].part_index, chain.len), (1, 2));
    assert!((chain.joints[1].soft - 0.06).abs() < 1e-6);
    assert_eq!(eng.paintings[0].part, vec![0, 1, -1, -1]);

    let got = dots_at(&mut eng, 0.37, 1.0);
    for k in [0, 2, 3] {
        assert_dot(got[k], [rest[k][0], rest[k][1], 0.0], &format!("dot {k} must stay put"));
    }
    let moved = (f64::from(got[1][0]) - rest[1][0]).hypot(f64::from(got[1][1]) - rest[1][1]);
    assert!(moved > 0.01, "the limb swings (moved {moved})");
}

// ---- Multiplane layer motion (web `Backplate`) and hold effects (web `swayed`) ----

/// One painted layer entity `layer` (100×100 painting, strokes at painting pixels `rest`) held
/// at the centre in scene `living` (form `main`, with `effects`) and scene `calm` (form
/// `still`: the same painting, or a copy of it under another name when `other_painting`).
fn layer_book(rest: &[[f64; 2]], backplates: Value, effects: Value, size: f64, other_painting: bool) -> BrushworkEngine {
    let xs: Vec<f64> = rest.iter().map(|p| p[0]).collect();
    let ys: Vec<f64> = rest.iter().map(|p| p[1]).collect();
    let painting = serde_json::json!({ "width": 100, "height": 100, "palette": ["#ffffff"], "x": xs, "y": ys });
    let still = if other_painting { "copy_paint" } else { "layer_paint" };
    let book = serde_json::json!({
        "paintings": { "layer_paint": painting.clone(), "copy_paint": painting },
        "entities": { "layer": { "brush": 0.5, "forms": {
            "main": { "painting": "layer_paint" }, "still": { "painting": still }
        } } },
        "backplates": backplates,
        "scenes": [
            { "name": "living", "holds": { "layer": { "as": "main", "at": [0.0, 0.0], "size": size, "depth": 0.1, "effects": effects } } },
            { "name": "calm", "holds": { "layer": { "as": "still", "at": [0.0, 0.0], "size": size, "depth": 0.1 } } }
        ]
    });
    BrushworkEngine::from_book_value(&book, 1024).unwrap()
}

/// Steps at `moment` on storyboard position `sb` (640×480: unit 640, centre 320×240) and reads
/// every stroke as `[p0x, p0y, px, py, radius, depth, alpha]`.
fn strokes_at(eng: &mut BrushworkEngine, moment: f64, sb: f64) -> Vec<[f32; 7]> {
    eng.step(moment, 1.0 / 60.0, 640.0, 480.0, None, Some(sb), false);
    eng.instance_bytes()
        .chunks_exact(BRUSHWORK_INSTANCE_STRIDE_BYTES)
        .map(|c| {
            let f = |o: usize| f32::from_le_bytes(c[o..o + 4].try_into().unwrap());
            [f(0), f(4), f(8), f(12), f(16), f(20), f32::from(c[27])]
        })
        .collect()
}

fn near(got: f32, want: f32, what: &str) {
    assert!((got - want).abs() < 1e-2, "{what}: got {got}, want {want}");
}

#[test]
fn layer_motion_moving_hold_effect_glides_to_and_fro_and_never_smears() {
    let fx = serde_json::json!([{ "move": [0.4, -0.2, 0.06], "duration": 10.0, "returns": true }]);
    let mut eng = layer_book(&[[50.0, 50.0]], serde_json::json!([]), fx, 0.1, false);
    // share = -cos(pi * t / duration) / 2: from -1/2 of the move, through rest, to +1/2, and back.
    for (m, share) in [(0.0, -0.5_f32), (5.0, 0.0), (10.0, 0.5), (20.0, -0.5), (1e6, -0.5)] {
        let s = strokes_at(&mut eng, m, 0.0)[0];
        near(s[2], 320.0 + 0.4 * share * 640.0, &format!("t={m} x"));
        near(s[3], 240.0 - 0.2 * share * 640.0, &format!("t={m} y"));
        near(s[5], 0.1 + 0.06 * share, &format!("t={m} depth"));
    }
    // One 60 fps frame stays within a stroke: it ribbons from where it was.
    strokes_at(&mut eng, 5.0, 0.0);
    let s = strokes_at(&mut eng, 5.0 + 1.0 / 60.0, 0.0)[0];
    assert!(s[0] != s[2] && (s[2] - s[0]).abs() < s[4], "a small step ribbons: {s:?}");
    // A step spanning the gap between strokes (still short of the legacy ribbon cap) never smears.
    let s = strokes_at(&mut eng, 5.3, 0.0)[0];
    assert_eq!([s[0], s[1]], [s[2], s[3]], "a cohesive glide is set down whole: {s:?}");

    // Effects that do not return, or have no duration, are left out (web `said.js`).
    let bad = serde_json::json!([
        { "move": [0.4, 0.0], "duration": 10.0 },
        { "move": [0.4, 0.0], "duration": 0.0, "returns": true },
        { "move": [0.4], "duration": 3.0, "returns": true }
    ]);
    let mut still = layer_book(&[[50.0, 50.0]], serde_json::json!([]), bad, 0.1, false);
    let s = strokes_at(&mut still, 0.0, 0.0)[0];
    assert_eq!([s[2], s[3]], [320.0, 240.0]);
}

#[test]
fn layer_motion_anchored_sway_plants_the_ground_and_parallax_offsets_the_page() {
    let bp = serde_json::json!([{ "id": "layer", "sway": [0.03, 1.6, 0.9] }]);
    // a root at v = 0.95 (below the anchor) and a canopy stroke at the top row
    let mut eng = layer_book(&[[50.0, 95.0], [60.0, 0.0]], bp, serde_json::json!([]), 1.0, false);
    let mut canopy_moved = false;
    for i in 0..80 {
        let s = strokes_at(&mut eng, f64::from(i) * 0.173, 0.0);
        near(s[0][2], 320.0, "root x");
        near(s[0][3], 240.0 + 0.45 * 640.0, "root y");
        canopy_moved |= (s[1][2] - (320.0 + 0.1 * 640.0)).abs() > 2.0;
        assert!((s[1][2] - (320.0 + 0.1 * 640.0)).abs() <= 0.03 * 640.0 + 0.1);
    }
    assert!(canopy_moved, "the canopy sways");

    // Parallax: the cosine clock carries the whole layer in page units, at every depth alike.
    let bp = serde_json::json!([{ "id": "layer", "parallax": [0.02, 0.01], "parallaxDuration": 10.0 }]);
    let mut eng = layer_book(&[[50.0, 50.0]], bp, serde_json::json!([]), 1.0, false);
    let s = strokes_at(&mut eng, 0.0, 0.0)[0];
    near(s[2], 320.0 - 0.01 * 640.0, "parallax x at t=0");
    near(s[3], 240.0 - 0.005 * 640.0, "parallax y at t=0");
    let s = strokes_at(&mut eng, 10.0, 0.0)[0];
    near(s[2], 320.0 + 0.01 * 640.0, "parallax x at t=10");
}

#[test]
fn layer_motion_pulse_fades_the_layer_off_and_back_without_ribboning() {
    let bp = serde_json::json!([{ "id": "layer", "opacity": 0.8, "pulse": [0.0, 1.0, 8.0] }]);
    let mut eng = layer_book(&[[50.0, 50.0], [20.0, 30.0]], bp, serde_json::json!([]), 1.0, false);
    let on = strokes_at(&mut eng, 2.0, 0.0);
    assert_eq!(on.len(), 2);
    assert_eq!(on[0][6], (232.0_f32 / 255.0 * 0.8 * 255.0).round(), "peak: opacity x pulse");
    let half = strokes_at(&mut eng, 0.0, 0.0);
    assert_eq!(half[0][6], (232.0_f32 / 255.0 * 0.4 * 255.0).round(), "midpoint: half");
    assert!(strokes_at(&mut eng, 6.0, 0.0).is_empty(), "trough: skipped");
    assert_eq!(eng.entity_bounds()[0].visible, 0);
    let back = strokes_at(&mut eng, 10.0, 0.0);
    assert_eq!(back.len(), 2);
    assert_eq!([back[1][0], back[1][1]], [back[1][2], back[1][3]], "fresh strokes, no stale ribbon");

    let hidden = serde_json::json!([{ "id": "layer", "visible": false }]);
    let mut eng = layer_book(&[[50.0, 50.0]], hidden, serde_json::json!([]), 1.0, false);
    assert!(strokes_at(&mut eng, 1.0, 0.0).is_empty());
}

#[test]
fn layer_motion_zero_motion_and_unmatched_backplates_leave_the_book_as_it_was() {
    let rest = [[50.0, 50.0], [10.0, 80.0], [90.0, 5.0]];
    let mut legacy = layer_book(&rest, serde_json::json!([]), serde_json::json!([]), 1.12, false);
    let plain = serde_json::json!([
        { "id": "layer" },
        // web-only planes (no painted entity of that id) change nothing natively
        { "id": "ghost", "visible": false, "parallax": [0.05, 0.01] }
    ]);
    let mut layered = layer_book(&rest, plain, serde_json::json!([]), 1.12, false);
    assert!(layered.entities[0].layer_motion.is_some());
    for m in [0.0, 1.3, 47.0] {
        let (a, b) = (strokes_at(&mut legacy, m, 0.0), strokes_at(&mut layered, m, 0.0));
        assert_eq!(a.len(), b.len());
        for (sa, sb) in a.iter().zip(&b) {
            for k in 0..7 {
                assert!((sa[k] - sb[k]).abs() < 1e-3, "t={m} field {k}: {sa:?} vs {sb:?}");
            }
        }
    }
}

#[test]
fn layer_motion_same_painting_scene_change_cross_fades_in_place() {
    let rest = [[50.0, 50.0], [10.0, 80.0], [90.0, 5.0]];
    let at_rest: Vec<[f32; 2]> = rest
        .iter()
        .map(|p| [320.0 + (p[0] as f32 / 100.0 - 0.5) * 640.0, 240.0 + (p[1] as f32 / 100.0 - 0.5) * 640.0])
        .collect();
    let mut same = layer_book(&rest, serde_json::json!([{ "id": "layer" }]), serde_json::json!([]), 1.0, false);
    for sb in [0.0, 0.25, 0.5, 0.75, 1.0] {
        let s = strokes_at(&mut same, 3.7, sb);
        for (k, want) in at_rest.iter().enumerate() {
            near(s[k][2], want[0], &format!("sb={sb} stroke {k} x"));
            near(s[k][3], want[1], &format!("sb={sb} stroke {k} y"));
        }
    }
    // Two different paintings still disperse through the morph, as before.
    let mut other = layer_book(&rest, serde_json::json!([]), serde_json::json!([]), 1.0, true);
    let s = strokes_at(&mut other, 3.7, 0.5);
    let spread: f32 = s.iter().zip(&at_rest).map(|(g, w)| (g[2] - w[0]).hypot(g[3] - w[1])).sum();
    assert!(spread > 5.0, "a real morph disperses (spread {spread})");
}

// ---- Entity ranges, picking and id-addressed overrides ----

/// One-scene book: each `(id, painting, hold)` gets its own 100×100 white painting (the given
/// `x` / `y` / `o` fields) held as `main` at size 1, so in a 640×480 frame a painting pixel
/// `(50, 50)` held `at: [ax, ay]` lands at `(320 + 640·ax, 240 + 640·ay)` with radius ~3.5 px.
fn pick_book(ents: &[(&str, Value, Value)]) -> BrushworkEngine {
    let (mut paintings, mut entities, mut holds) = (Map::new(), Map::new(), Map::new());
    for (id, painting, hold) in ents {
        let mut p = painting.clone();
        p["width"] = serde_json::json!(100);
        p["height"] = serde_json::json!(100);
        p["palette"] = serde_json::json!(["#ffffff"]);
        let key = format!("{id}_paint");
        paintings.insert(key.clone(), p);
        entities.insert(id.to_string(), serde_json::json!({ "brush": 0.5, "forms": { "main": { "painting": key } } }));
        let mut h = hold.clone();
        h["as"] = serde_json::json!("main");
        h["size"] = serde_json::json!(1.0);
        holds.insert(id.to_string(), h);
    }
    let book = serde_json::json!({
        "paintings": paintings, "entities": entities,
        "scenes": [{ "name": "s", "holds": holds }]
    });
    BrushworkEngine::from_book_value(&book, 1024).unwrap()
}

fn dot(at: [f64; 2], depth: f64) -> (Value, Value) {
    (serde_json::json!({ "x": [50], "y": [50] }), serde_json::json!({ "at": at, "depth": depth }))
}

fn frame_at(eng: &mut BrushworkEngine, moment: f64) {
    eng.step(moment, 1.0 / 60.0, 640.0, 480.0, None, Some(0.0), false);
}

fn picked(eng: &BrushworkEngine, x: f32, y: f32, tolerance: f32) -> Option<&str> {
    eng.pick_entity(x, y, tolerance).and_then(|i| eng.entity_id(i))
}

/// Ranges cover every instance exactly once, back to front, without gaps.
fn assert_ranges_tile(eng: &BrushworkEngine) {
    let mut next = 0u32;
    for r in eng.entity_ranges() {
        assert_eq!(r.first, next, "ranges are contiguous: {:?}", eng.entity_ranges());
        assert!(r.count > 0);
        next += r.count;
    }
    assert_eq!(next as usize, eng.instance_count());
}

#[test]
fn entity_ranges_follow_draw_order_and_picks_take_the_topmost_overlap_then_reverse() {
    let (bp, bh) = dot([0.0, 0.0], 0.5);
    let (fp, fh) = dot([0.01, 0.0], 0.0);
    let mut eng = pick_book(&[("back", bp.clone(), bh.clone()), ("front", fp.clone(), fh.clone())]);
    frame_at(&mut eng, 0.0);
    assert_ranges_tile(&eng);
    let (back, front) = (eng.entity_index_of("back").unwrap(), eng.entity_index_of("front").unwrap());
    let owners: Vec<u32> = eng.entity_ranges().iter().map(|r| r.entity_index).collect();
    assert_eq!(owners, vec![back as u32, front as u32], "farther first");

    // back at x=320, front at x=326.4, both ~3.5 px: 323.2 is under both, the later one wins.
    assert_eq!(picked(&eng, 323.2, 240.0, 0.0), Some("front"));
    assert_eq!(picked(&eng, 317.5, 240.0, 0.0), Some("back"), "only the lower stroke covers here");
    assert_eq!(picked(&eng, 360.0, 240.0, 4.0), None);

    // Tolerance reaches just past the footprint, nearest wins, and is clamped.
    // (rest dabs lie along angle 0, so straight down from the centre the reach is the radius,
    // shrunk by depth exactly as the shader does: depth 0 → depth_t = 0.25 / 1.35)
    let r = f32::from_le_bytes(eng.instance_bytes()[16..20].try_into().unwrap());
    let edge = 240.0 + r * (1.0 - 0.25 * 0.22 * (0.25 / 1.35));
    assert_eq!(picked(&eng, 326.4, edge + 1.5, 1.0), None);
    assert_eq!(picked(&eng, 326.4, edge + 1.5, 2.0), Some("front"));
    assert_eq!(picked(&eng, 326.4, edge + 50.0, 1e9), None, "tolerance clamps to 32 px");
    assert_eq!(picked(&eng, 326.4, edge + 1.5, f32::NAN), None, "NaN tolerance is 0");
    assert_eq!(picked(&eng, f32::NAN, 240.0, 4.0), None);

    // Reversal: swap the depths and the overlap belongs to the other entity.
    let (bh2, fh2) = (serde_json::json!({ "at": [0.0, 0.0], "depth": 0.0 }), serde_json::json!({ "at": [0.01, 0.0], "depth": 0.5 }));
    let mut flipped = pick_book(&[("back", bp, bh2), ("front", fp, fh2)]);
    frame_at(&mut flipped, 0.0);
    let owners: Vec<u32> = flipped.entity_ranges().iter().map(|r| r.entity_index).collect();
    assert_eq!(owners, vec![front as u32, back as u32]);
    assert_eq!(picked(&flipped, 323.2, 240.0, 0.0), Some("back"));

    // Identity: ids round-trip, an identity override draws the same bytes, unknown ids refuse.
    assert_eq!(eng.entity_id(front), Some("front"));
    assert_eq!(eng.entity_index_of("nobody"), None);
    let baseline = eng.instance_bytes().to_vec();
    assert!(eng.set_entity_override_by_id("front", 1.0, 1.0, 0.0, 0.0));
    frame_at(&mut eng, 0.0);
    assert_eq!(eng.instance_bytes(), baseline.as_slice());
    assert!(!eng.set_entity_override_by_id("nobody", 2.0, 1.0, 0.0, 0.0));
    assert!(!eng.set_entity_override(99, 2.0, 1.0, 0.0, 0.0));
}

#[test]
fn picks_follow_the_shader_capsule_for_elongated_rest_dabs_and_capped_long_ribbons() {
    // A vertical (a = 90°), fully elongated (rl = 28) rest dab: reaches well past its radius
    // along its angle, but not across it.
    let dab = serde_json::json!({ "x": [50], "y": [50], "a": [90], "rl": [28] });
    let mut eng = pick_book(&[("dab", dab, serde_json::json!({ "at": [0.0, 0.0], "depth": 0.0 }))]);
    frame_at(&mut eng, 0.0);
    let r = f32::from_le_bytes(eng.instance_bytes()[16..20].try_into().unwrap());
    let r_eff = r * (1.0 - 0.25 * 0.22 * (0.25 / 1.35));
    let half = r_eff * (0.28 + 1.05);
    assert_eq!(picked(&eng, 320.0, 240.0 + r_eff + half - 0.3, 0.0), Some("dab"), "along the dab");
    assert_eq!(picked(&eng, 320.0 + r_eff + 0.5, 240.0, 0.0), None, "across it, only the radius");

    // A long ribbon (p0 → p1 = 200 px): the shader draws a centred capsule capped at 4.5 radii,
    // so its far ends are empty space.
    let off = 0;
    let b = &mut eng.instance_bytes;
    b[off..off + 4].copy_from_slice(&120.0_f32.to_le_bytes());
    b[off + 4..off + 8].copy_from_slice(&240.0_f32.to_le_bytes());
    b[off + 8..off + 12].copy_from_slice(&320.0_f32.to_le_bytes());
    let cap = r_eff * 4.5;
    assert_eq!(picked(&eng, 220.0 - cap - r_eff + 0.3, 240.0, 0.0), Some("dab"));
    assert_eq!(picked(&eng, 125.0, 240.0, 0.0), None, "p0 end is not painted");
    assert_eq!(picked(&eng, 315.0, 240.0, 0.0), None, "p1 end is not painted");
}

#[test]
fn picks_fall_through_gaps_and_zero_alpha_strokes_and_track_moved_and_hidden_entities() {
    let (gp, gh) = dot([0.0, 0.0], 0.5);
    let fence = serde_json::json!({ "x": [30, 70], "y": [50, 50] });
    let veil = serde_json::json!({ "x": [50], "y": [50], "o": [0] });
    let mut eng = pick_book(&[
        ("ground", gp, gh),
        ("fence", fence, serde_json::json!({ "at": [0.0, 0.0], "depth": 0.0 })),
        ("veil", veil, serde_json::json!({ "at": [0.0, 0.0], "depth": -0.5 })),
    ]);
    frame_at(&mut eng, 0.0);
    assert_ranges_tile(&eng);
    let veil_idx = eng.entity_index_of("veil").unwrap() as u32;
    let veil_range = *eng.entity_ranges().last().unwrap();
    assert_eq!(veil_range.entity_index, veil_idx, "the veil is drawn last");
    assert_eq!(eng.instance_bytes()[veil_range.first as usize * BRUSHWORK_INSTANCE_STRIDE_BYTES + 27], 0);

    // Fence posts at x=192 and x=448; the clear gap between them (and the invisible veil over
    // it) lets the ground stroke underneath be hit.
    assert_eq!(picked(&eng, 320.0, 240.0, 2.0), Some("ground"));
    assert_eq!(picked(&eng, 192.0, 240.0, 2.0), Some("fence"));
    assert_eq!(picked(&eng, 448.0, 240.0, 0.0), Some("fence"));
    assert_eq!(picked(&eng, 256.0, 240.0, 2.0), None, "the gap itself is empty");

    // Moved: a preview offset carries the hit and the bounds with it; cancel puts both back.
    let ground = eng.entity_index_of("ground").unwrap();
    let rest_bounds = eng.entity_bounds()[ground];
    assert!(eng.set_entity_override_by_id("ground", 1.0, 1.0, 0.1, 0.0));
    frame_at(&mut eng, 0.0);
    assert_ranges_tile(&eng);
    assert_eq!(picked(&eng, 320.0, 240.0, 2.0), None);
    assert_eq!(picked(&eng, 384.0, 240.0, 0.0), Some("ground"));
    near(eng.entity_bounds()[ground].min_x, rest_bounds.min_x + 64.0, "moved bounds");

    // Hidden: a zero-alpha preview emits nothing for it, so it cannot be hit.
    assert!(eng.set_entity_override_by_id("ground", 1.0, 0.0, 0.0, 0.0));
    frame_at(&mut eng, 0.0);
    assert_ranges_tile(&eng);
    assert!(eng.entity_ranges().iter().all(|r| r.entity_index as usize != ground));
    assert_eq!(eng.entity_bounds()[ground].visible, 0);
    assert_eq!(picked(&eng, 320.0, 240.0, 2.0), None);

    eng.clear_all_entity_overrides();
    frame_at(&mut eng, 0.0);
    assert_eq!(picked(&eng, 320.0, 240.0, 2.0), Some("ground"));
    assert_eq!(eng.entity_bounds()[ground], rest_bounds);
}

#[test]
fn preview_and_cancel_forget_only_the_edited_entitys_ribbon_trail() {
    let (ep, eh) = dot([0.0, 0.0], 0.0);
    // A slow drifter ribbons from frame to frame (well inside the ribbon cap).
    let mut book_ents = vec![("edited", ep, eh)];
    book_ents.push(("drifter", serde_json::json!({ "x": [50], "y": [50] }), serde_json::json!({ "at": [0.0, 0.3], "depth": 0.5 })));
    let mut eng = pick_book(&book_ents);
    let drifter = eng.entity_index_of("drifter").unwrap();
    let drift_form = &mut eng.entities[drifter].forms[0];
    drift_form.runs = Some(RunMotion { by_x: 1.0, by_y: 0.0, speed: 0.01, round: true });

    let stroke_of = |eng: &BrushworkEngine, id: &str| -> [f32; 4] {
        let idx = eng.entity_index_of(id).unwrap() as u32;
        let r = eng.entity_ranges().iter().find(|r| r.entity_index == idx).unwrap();
        let c = &eng.instance_bytes()[r.first as usize * BRUSHWORK_INSTANCE_STRIDE_BYTES..];
        let f = |o: usize| f32::from_le_bytes(c[o..o + 4].try_into().unwrap());
        [f(0), f(4), f(8), f(12)]
    };
    let ribbons = |s: [f32; 4]| s[0] != s[2] || s[1] != s[3];

    frame_at(&mut eng, 1.0);
    frame_at(&mut eng, 1.0 + 1.0 / 60.0);
    assert!(ribbons(stroke_of(&eng, "drifter")));

    // A 6.4 px preview nudge is under the ribbon cap, yet the edited stroke is set down whole.
    assert!(eng.set_entity_override_by_id("edited", 1.0, 1.0, 0.01, 0.0));
    frame_at(&mut eng, 1.0 + 2.0 / 60.0);
    let s = stroke_of(&eng, "edited");
    assert!(!ribbons(s), "no stale ribbon after preview: {s:?}");
    near(s[2], 326.4, "previewed x");
    assert!(ribbons(stroke_of(&eng, "drifter")), "other entities keep their trail");

    // Re-sending the same preview keeps trails; cancel sets it down whole at rest again.
    assert!(eng.set_entity_override_by_id("edited", 1.0, 1.0, 0.01, 0.0));
    assert_eq!(eng.prev_slots[eng.entities[eng.entity_index_of("edited").unwrap()].forms[0].prev_slot_idx.unwrap()].valid_len, 1);
    eng.clear_all_entity_overrides();
    frame_at(&mut eng, 1.0 + 3.0 / 60.0);
    let s = stroke_of(&eng, "edited");
    assert!(!ribbons(s), "no stale ribbon after cancel: {s:?}");
    near(s[2], 320.0, "cancelled x");
    assert!(ribbons(stroke_of(&eng, "drifter")));
}

#[test]
fn entity_ranges_and_picks_reflect_only_instances_the_budget_kept() {
    // 1024 one-dot entities drawn before `late` (depth -1.0): the 1024-instance budget fills
    // across the first 1024 entities and drops `late` cleanly with no range and no hit.
    let mut ents: Vec<(String, Value, Value)> = (0..1024)
        .map(|k| {
            let (p, h) = dot([0.0, 0.0], 0.0);
            (format!("e{k:04}"), p, h)
        })
        .collect();
    let (lp, lh) = dot([0.4, 0.3], -1.0);
    ents.push(("late".into(), lp, lh));
    let borrowed: Vec<(&str, Value, Value)> = ents.iter().map(|(id, p, h)| (id.as_str(), p.clone(), h.clone())).collect();
    let mut eng = pick_book(&borrowed);
    frame_at(&mut eng, 0.0);

    assert_eq!(eng.instance_count(), 1024);
    assert_ranges_tile(&eng);
    assert_eq!(eng.entity_ranges().len(), 1024, "`late` emitted nothing and has no range");
    let late = eng.entity_index_of("late").unwrap();
    assert!(eng.entity_ranges().iter().all(|r| r.entity_index as usize != late));
    assert_eq!(eng.entity_bounds()[late].visible, 0);
    assert_eq!(picked(&eng, 320.0 + 256.0, 240.0 + 192.0, 4.0), None, "a dropped entity cannot be hit");

    // The pile at the centre belongs to whichever of its entities was drawn last.
    let top = eng.entity_ranges().last().unwrap().entity_index;
    assert_eq!(eng.pick_entity(320.0, 240.0, 0.0), Some(top as usize));
}

#[test]
fn proportional_budget_avoids_fifty_percent_cliff_and_excludes_hidden_holds() {
    // 1025 visible dots + 5000 hidden (`alpha: 0`) dots under a 1024 budget:
    // hidden hold consumes ZERO budget, and visible dots utilize 1024/1024 (no 50% cliff!).
    let xs_1025: Vec<i32> = (0..1025).map(|i| i % 100).collect();
    let ys_1025: Vec<i32> = (0..1025).map(|i| (i / 100) % 100).collect();
    let xs_5000: Vec<i32> = (0..5000).map(|i| i % 100).collect();
    let ys_5000: Vec<i32> = (0..5000).map(|i| (i / 100) % 100).collect();
    let mut eng = pick_book(&[
        ("visible_hero", serde_json::json!({ "x": xs_1025, "y": ys_1025 }), serde_json::json!({ "at": [0.0, 0.0], "depth": 0.0 })),
        ("hidden_sky", serde_json::json!({ "x": xs_5000, "y": ys_5000 }), serde_json::json!({ "at": [0.0, 0.0], "depth": 1.0, "alpha": 0.0 })),
    ]);
    frame_at(&mut eng, 0.0);
    assert_eq!(eng.instance_count(), 1024, "must fill 1024/1024 without 50% integer-stride cliff");
    let hidden_idx = eng.entity_index_of("hidden_sky").unwrap() as u32;
    assert!(eng.entity_ranges().iter().all(|r| r.entity_index != hidden_idx));
}

#[test]
fn per_dot_z_survives_json_and_dwpt_decoding_and_unknown_shapes_fail_closed() {
    // 1. Per-dot `z` shifts depth when rotated by a hold `turn` (so 3D paintings foreshorten cleanly).
    let book_z = serde_json::json!({
        "paintings": {
            "cube_dots": {
                "width": 100,
                "height": 100,
                "palette": ["#ffffff"],
                "x": [50, 50],
                "y": [50, 50],
                "z": [-40, 40],
                "c": [0, 0]
            }
        },
        "entities": {
            "cube": { "brush": 0.5, "forms": { "main": { "painting": "cube_dots" } } }
        },
        "scenes": [{
            "name": "s1",
            "holds": {
                "cube": { "at": [0.0, 0.0], "size": 0.5, "turn": { "axis": "upright", "angle": 1.5707963 } }
            }
        }]
    });
    let mut eng = BrushworkEngine::from_book_value(&book_z, 1024).expect("valid 3D painting book");
    eng.step(0.0, 1.0 / 60.0, 640.0, 480.0, Some("s1"), None, true);
    assert_eq!(eng.instance_count(), 2);
    let bytes = eng.instance_bytes();
    let x0 = f32::from_le_bytes(bytes[8..12].try_into().unwrap());
    let x1 = f32::from_le_bytes(bytes[48 + 8..48 + 12].try_into().unwrap());
    assert!(
        (x0 - x1).abs() > 20.0,
        "90-degree Y turn must separate dots with opposite z={x0} vs {x1}"
    );

    // 2. Same 3D painting round-tripped through `.dwpt` preserves `z`.
    let dwpt_bytes = crate::dwpt::encode_painting_json_to_dwpt(
        book_z["paintings"]["cube_dots"].as_object().unwrap(),
    )
    .expect("encode dwpt");
    let book_dwpt = serde_json::json!({
        "paintings": {
            "cube_dots": { "format": "dwpt/v1", "asset": "sha256:cube" }
        },
        "entities": book_z["entities"],
        "scenes": book_z["scenes"],
    });
    let mut eng_dwpt = BrushworkEngine::from_book_with_assets(
        &book_dwpt,
        |k| (k == "sha256:cube").then_some(dwpt_bytes.as_slice()),
        1024,
    )
    .expect("load dwpt 3D painting");
    eng_dwpt.step(0.0, 1.0 / 60.0, 640.0, 480.0, Some("s1"), None, true);
    assert_eq!(eng_dwpt.instance_bytes(), bytes, "DWPT 3D painting must match JSON bit-for-bit");

    // 3. `runs.round` defaults to `false` (matching JS `painted.js`), not wrapping silently.
    let book_runs = serde_json::json!({
        "paintings": {
            "p": { "width": 100, "height": 100, "palette": ["#ffffff"], "x": [50], "y": [50], "c": [0] }
        },
        "entities": {
            "runner": {
                "brush": 0.5,
                "forms": { "main": { "painting": "p", "runs": { "by": [1.0, 0.0], "speed": 0.2 } } }
            }
        },
        "scenes": [{ "name": "s1", "holds": { "runner": { "at": [0.0, 0.0], "size": 0.5 } } }]
    });
    let eng_runs = BrushworkEngine::from_book_value(&book_runs, 1024).expect("runs book");
    assert!(!eng_runs.entities[0].forms[0].runs.as_ref().unwrap().round);

    // 4. Unsupported formula shapes fail closed instead of silently becoming an orb, while named 3D shapes (`ball`, `torus knot`, etc.) succeed.
    let book_unknown_shape = serde_json::json!({
        "entities": {
            "planet": { "brush": 0.5, "forms": { "main": { "painting": { "shape": "curve", "dots": 64 } } } }
        },
        "scenes": [{ "name": "s1", "holds": { "planet": { "at": [0.0, 0.0], "size": 0.5 } } }]
    });
    let err = BrushworkEngine::from_book_value(&book_unknown_shape, 1024)
        .expect_err("unknown procedural shape must fail closed");
    assert!(err.contains("Unsupported procedural Brushwork shape"), "unexpected err: {err}");

    let book_ball = serde_json::json!({
        "entities": {
            "orb": { "brush": 0.5, "forms": { "main": { "painting": { "shape": "ball", "dots": 64 } } } }
        },
        "scenes": [{ "name": "s1", "holds": { "orb": { "at": [0.0, 0.0], "size": 0.5 } } }]
    });
    let mut eng_ball = BrushworkEngine::from_book_value(&book_ball, 1024).expect("ball shape");
    eng_ball.step(0.0, 1.0 / 60.0, 640.0, 480.0, Some("s1"), None, true);
    assert_eq!(eng_ball.instance_count(), 64);
}

#[test]
fn zero_dt_pause_freezes_pointer_wake_and_navigation() {
    let book = serde_json::json!({
        "entities": {
            "orb": { "brush": 0.5, "forms": { "main": { "painting": { "shape": "orb", "dots": 16 } } } }
        },
        "scenes": [
            { "name": "s1", "holds": { "orb": { "at": [-0.3, 0.0], "size": 0.3 } } },
            { "name": "s2", "holds": { "orb": { "at": [ 0.3, 0.0], "size": 0.3 } } }
        ]
    });
    let mut eng = BrushworkEngine::from_book_value(&book, 1024).expect("book");
    eng.set_pointer(0.5, 0.5, true, true);
    eng.step(0.0, 1.0 / 60.0, 640.0, 480.0, Some("s1"), None, false);
    eng.set_pointer(0.8, 0.5, true, true);
    eng.step(1.0 / 60.0, 1.0 / 60.0, 640.0, 480.0, Some("s2"), None, false);

    // Release pointer & start stepping while paused (`dt = 0.0`): wake energy & nav progress must stay frozen.
    eng.set_pointer(0.8, 0.5, false, false);
    let energy_before = eng.pointer_energy;
    let vx_before = eng.pointer_vx;
    let nav_before = eng.nav;
    assert!(energy_before > 0.0, "expected active pointer energy before pause");
    assert!(nav_before.is_some(), "expected in-flight navigation before pause");

    for _ in 0..10 {
        eng.step(1.0 / 60.0, 0.0, 640.0, 480.0, Some("s2"), None, false);
    }
    assert_eq!(eng.pointer_energy, energy_before, "paused dt=0 must not decay pointer energy");
    assert_eq!(eng.pointer_vx, vx_before, "paused dt=0 must not decay pointer velocity");
    assert_eq!(eng.nav, nav_before, "paused dt=0 must not advance non-authored navigation");
}

#[test]
fn book_look_knobs_and_hold_dots_brush_reach_engine_params_and_instances_and_hidden_holds_do_not_cover_planes() {
    let book = serde_json::json!({
        "look": { "glow": 1.45, "relief": 0.9, "ground": [16, 20, 32], "lightX": -0.25, "lightY": 0.4, "lightHeight": 1.2 },
        "paintings": {
            "sky_p": { "w": 100, "h": 100, "palette": ["#112233"], "x": [50], "y": [50], "c": [0] }
        },
        "backplates": [
            { "id": "sky", "imageUrl": "data:image/png;base64,AAAA", "painting": "sky_p", "depth": 0.9, "size": 1.0 }
        ],
        "entities": {
            "orb": { "brush": 0.4, "forms": { "main": { "painting": { "shape": "ball", "dots": 64 } } } },
            "sky": { "forms": { "main": { "painting": "sky_p" } } }
        },
        "scenes": [{
            "name": "s1",
            "holds": {
                "orb": { "at": [0.0, 0.0], "size": 0.5, "dots": 24, "brush": 1.5 },
                "sky": { "at": [0.0, 0.0], "size": 1.0, "visible": false }
            }
        }]
    });

    // Hidden `sky` hold (`visible: false`) must NOT count as covering the visible `sky` Backplate!
    let uncovered = crate::uncovered_image_backplates(&book, |_| None);
    assert_eq!(uncovered, vec!["sky".to_string()]);

    let mut eng = BrushworkEngine::from_book_value(&book, 1024).expect("book");
    eng.step(0.0, 1.0 / 60.0, 640.0, 480.0, Some("s1"), None, false);

    // 1. `book.look` overrides reach `params_f32` while preserving untouched native defaults!
    let p = eng.params_f32();
    assert!((p[0] - 16.0 / 255.0).abs() < 1e-4, "ground.r: {}", p[0]);
    assert!((p[1] - 20.0 / 255.0).abs() < 1e-4, "ground.g: {}", p[1]);
    assert!((p[2] - 32.0 / 255.0).abs() < 1e-4, "ground.b: {}", p[2]);
    assert!((p[7] - 1.45).abs() < 1e-4, "glow: {}", p[7]);
    assert!((p[8] - 0.9).abs() < 1e-4, "relief: {}", p[8]);
    assert!((p[9] - 0.45).abs() < 1e-4, "untouched bristle keeps native default: {}", p[9]);
    assert!((p[10] - 0.35).abs() < 1e-4, "untouched paper keeps native default: {}", p[10]);
    assert!((p[16] - (-0.25)).abs() < 1e-4, "lightX: {}", p[16]);
    assert!((p[17] - 0.4).abs() < 1e-4, "lightY: {}", p[17]);
    assert!((p[18] - 1.2).abs() < 1e-4, "lightHeight: {}", p[18]);

    // 2. Per-hold `dots: 24` caps emitted instances to 24 (and hidden `sky` emits 0)!
    assert_eq!(eng.instance_count(), 24);

    // 3. Per-hold `brush: 1.5` produces larger stroke radius than default `brush: 0.4`!
    let mut small_book = book.clone();
    small_book["scenes"][0]["holds"]["orb"]["brush"] = serde_json::json!(0.1);
    let mut eng_small = BrushworkEngine::from_book_value(&small_book, 1024).expect("small book");
    eng_small.step(0.0, 1.0 / 60.0, 640.0, 480.0, Some("s1"), None, false);
    let radius_big = f32::from_le_bytes(eng.instance_bytes()[16..20].try_into().unwrap());
    let radius_small = f32::from_le_bytes(eng_small.instance_bytes()[16..20].try_into().unwrap());
    assert!(
        radius_big > radius_small * 1.5,
        "expected per-hold brush override to enlarge strokes ({radius_big} vs {radius_small})"
    );
}

#[test]
fn single_defaults_overlay_hidden_parent_subtree_and_full_native_gaps_hold_contract() {
    // 1. Concrete native surface knobs overlay onto ONE default table (setting `paper` does not reset `relief`/`bristle`/`glow`).
    let surface = serde_json::json!({
        "look": { "paper": 0.45, "bristle": 0.0, "ground": [1, 1, 1], "darker": 0.92, "smaller": 1.0, "darkFrom": -0.3, "darkOver": 0.62 },
        "entities": {
            "orb": { "forms": { "main": { "painting": { "shape": "ball", "dots": 32 } } } }
        },
        "scenes": [{ "name": "s1", "holds": { "orb": { "at": [0.0, 0.0], "size": 0.5 } } }]
    });
    assert!(
        crate::native_gaps(&surface, |_| None).is_empty(),
        "concrete native surface with ball should have zero native gaps"
    );
    let mut eng = BrushworkEngine::from_book_value(&surface, 1024).expect("surface");
    eng.step(0.0, 1.0 / 60.0, 640.0, 480.0, Some("s1"), None, false);
    let p = eng.params_f32();
    assert!((p[0] - 1.0 / 255.0).abs() < 1e-4, "[1,1,1] ground must stay #010101, got {}", p[0]);
    assert!((p[3] - 0.92).abs() < 1e-4, "darker: {}", p[3]);
    assert!((p[4] - 1.0).abs() < 1e-4, "smaller: {}", p[4]);
    assert!((p[5] - (-0.3)).abs() < 1e-4, "darkFrom: {}", p[5]);
    assert!((p[6] - 0.62).abs() < 1e-4, "darkOver: {}", p[6]);
    assert!((p[7] - 0.18).abs() < 1e-4, "untouched glow keeps default 0.18: {}", p[7]);
    assert!((p[8] - 0.55).abs() < 1e-4, "untouched relief keeps default 0.55: {}", p[8]);
    assert!(p[9].abs() < 1e-5, "explicit bristle=0 stays 0: {}", p[9]);
    assert!((p[10] - 0.45).abs() < 1e-4, "explicit paper=0.45: {}", p[10]);

    // 2. Hidden parent hides its entire child subtree in Rust (matching JS).
    let hidden_parent = serde_json::json!({
        "entities": {
            "ship": { "forms": { "main": { "painting": { "shape": "ball", "dots": 32 } } } },
            "lamp": { "forms": { "main": { "painting": { "shape": "ring", "dots": 32 } } } }
        },
        "scenes": [{
            "name": "s1",
            "holds": {
                "ship": {
                    "at": [0.0, 0.0],
                    "size": 0.5,
                    "visible": false,
                    "children": {
                        "lamp": { "at": [0.1, 0.0], "size": 0.3 }
                    }
                }
            }
        }]
    });
    let mut hp_eng = BrushworkEngine::from_book_value(&hidden_parent, 1024).expect("hidden parent");
    hp_eng.step(0.0, 1.0 / 60.0, 640.0, 480.0, Some("s1"), None, false);
    assert_eq!(hp_eng.instance_count(), 0, "hidden parent must hide nested child holds");

    // 3. Closed-world, reachability-aware `native_gaps` catches:
    //    - legacy presets, JS-only/unknown/mistyped look keys (`framed`, `trail`, `fat`, `glwo`, `mark: "stroke"`),
    //    - reachable JS-only & invalid shapes, malformed forms (`main: null`), empty/malformed paintings,
    //    - unknown `flows` ops, form `spin`, scene `after`/`wide`, inline `hold.is`, hold-level `runs`/`flows`,
    //    - while ignoring unreachable/unheld entities (zero false positives!).
    let gapped = serde_json::json!({
        "look": { "preset": "watercolour", "framed": 1, "trail": 0.5, "fat": 2.0, "glwo": 0.8, "mark": "stroke" },
        "paintings": {
            "empty_p": { "width": 100, "height": 100, "x": [], "y": [] }
        },
        "entities": {
            "world": {
                "forms": {
                    "main": {
                        "painting": { "shape": "earth", "dots": 32 },
                        "flows": [{ "bogusOp": 1 }],
                        "spin": { "rate": 0.2 }
                    }
                }
            },
            "typo": { "forms": { "main": { "painting": { "shape": "banana", "dots": 32 } } } },
            "dangling": { "forms": { "main": { "painting": "missing_paint" } } },
            "empty_paint_ent": { "forms": { "main": { "painting": "empty_p" } } },
            "null_form": { "forms": { "main": null } },
            "shorthand": { "kind": "orb" },
            "unused_earth": { "forms": { "main": { "painting": { "shape": "earth", "dots": 32 } } } }
        },
        "scenes": [{
            "name": "s1",
            "wide": 2.4,
            "holds": {
                "world": { "at": [0.0, 0.0], "size": 0.5, "runs": { "by": [1, 0], "speed": 0.1 } },
                "typo": { "at": [0.0, 0.0], "size": 0.5 },
                "dangling": { "at": [0.0, 0.0], "size": 0.5 },
                "empty_paint_ent": { "at": [0.0, 0.0], "size": 0.5 },
                "null_form": { "at": [0.0, 0.0], "size": 0.5 },
                "shorthand": { "at": [0.0, 0.0], "size": 0.5 },
                "inline_actor": { "is": { "shape": "ball", "dots": 16 }, "at": [0.0, 0.0], "size": 0.3 }
            }
        }]
    });
    let gaps = crate::native_gaps(&gapped, |_| None);
    assert!(gaps.iter().any(|g| matches!(g, crate::NativeGap::UnsupportedLookPreset { preset } if preset == "watercolour")));
    assert!(gaps.iter().any(|g| matches!(g, crate::NativeGap::UnsupportedLookFeature { feature, .. } if feature == "framed")));
    assert!(gaps.iter().any(|g| matches!(g, crate::NativeGap::UnsupportedLookFeature { feature, .. } if feature == "trail")));
    assert!(gaps.iter().any(|g| matches!(g, crate::NativeGap::UnsupportedLookFeature { feature, .. } if feature == "fat")));
    assert!(gaps.iter().any(|g| matches!(g, crate::NativeGap::UnsupportedLookFeature { feature, .. } if feature == "glwo")));
    assert!(gaps.iter().any(|g| matches!(g, crate::NativeGap::UnsupportedLookFeature { feature, .. } if feature == "mark")));
    assert!(gaps.iter().any(|g| g.is_js_only_shape()));
    assert!(gaps.iter().any(|g| g.is_invalid_shape()));
    assert!(gaps.iter().any(|g| matches!(g, crate::NativeGap::UnsupportedFlowOp { .. })));
    assert!(gaps.iter().any(|g| matches!(g, crate::NativeGap::UnsupportedFormFeature { feature, .. } if feature == "spin")));
    assert!(gaps.iter().any(|g| matches!(g, crate::NativeGap::UnsupportedSceneFeature { feature, .. } if feature == "wide")));
    assert!(gaps.iter().any(|g| matches!(g, crate::NativeGap::MissingPainting { painting, .. } if painting == "missing_paint")));
    assert!(gaps.iter().any(|g| matches!(g, crate::NativeGap::MissingPainting { painting, .. } if painting.starts_with("empty_p"))));
    assert!(gaps.iter().any(|g| matches!(g, crate::NativeGap::UnsupportedEntity { entity, .. } if entity == "null_form")));
    assert!(gaps.iter().any(|g| matches!(g, crate::NativeGap::UnsupportedEntity { entity, .. } if entity == "shorthand")));
    assert!(gaps.iter().any(|g| matches!(g, crate::NativeGap::UnsupportedHoldFeature { hold, feature, .. } if hold == "inline_actor" && feature == "is")));
    assert!(gaps.iter().any(|g| matches!(g, crate::NativeGap::UnsupportedHoldFeature { hold, feature, .. } if hold == "world" && feature == "runs")));
    // Unreachable/unused entity must NOT cause a false positive!
    assert!(!gaps.iter().any(|g| matches!(g, crate::NativeGap::UnsupportedShape { entity, .. } if entity == "unused_earth")));

    // 4. All-hidden scene graph with an unheld JS-only entity: `native_gaps()` returns [] AND
    //    `BrushworkEngine::from_book_value` succeeds with 0 instances (zero ReachableForms mismatch).
    let all_hidden = serde_json::json!({
        "entities": {
            "unused_earth": { "forms": { "main": { "painting": { "shape": "earth", "dots": 32 } } } }
        },
        "scenes": [{
            "name": "s1",
            "holds": {
                "unused_earth": { "at": [0.0, 0.0], "size": 0.5, "visible": false }
            }
        }]
    });
    assert!(crate::native_gaps(&all_hidden, |_| None).is_empty());
    let mut all_hidden_eng = BrushworkEngine::from_book_value(&all_hidden, 1024).expect("all-hidden scene graph must load");
    all_hidden_eng.step(0.0, 1.0 / 60.0, 640.0, 480.0, Some("s1"), None, false);
    assert_eq!(all_hidden_eng.instance_count(), 0);

    // 5. Strict closed-world allowlists catch `glwo: 0`, boolean `glow: true`, `is: null` on missing
    //    entity, form `body`/`still`, swing `axis`, and `thread.palette`.
    let strict_cases = serde_json::json!({
        "look": { "glwo": 0, "glow": true },
        "entities": {
            "e1": {
                "forms": {
                    "main": {
                        "painting": { "shape": "ball", "dots": 32 },
                        "still": true,
                        "swing": [{ "about": [0, 0], "angle": 0.2, "duration": 2.0, "axis": [0, 1, 0] }]
                    }
                }
            },
            "t1": {
                "forms": {
                    "main": {
                        "thread": { "palette": ["#ffffff"], "speed": 0.1 }
                    }
                }
            }
        },
        "scenes": [{
            "name": "s1",
            "holds": {
                "e1": { "at": [0, 0], "size": 0.5 },
                "t1": { "at": [0, 0], "size": 0.5 },
                "missing_ent": { "is": null, "at": [0, 0], "size": 0.5 }
            }
        }]
    });
    let sgaps = crate::native_gaps(&strict_cases, |_| None);
    assert!(sgaps.iter().any(|g| matches!(g, crate::NativeGap::UnsupportedLookFeature { feature, .. } if feature == "glwo")));
    assert!(sgaps.iter().any(|g| matches!(g, crate::NativeGap::UnsupportedLookFeature { feature, .. } if feature == "glow")));
    assert!(sgaps.iter().any(|g| matches!(g, crate::NativeGap::UnsupportedFormFeature { feature, .. } if feature == "still")));
    assert!(sgaps.iter().any(|g| matches!(g, crate::NativeGap::UnsupportedFormFeature { feature, .. } if feature == "swing.axis")));
    assert!(sgaps.iter().any(|g| matches!(g, crate::NativeGap::UnsupportedFormFeature { feature, .. } if feature == "thread.palette")));
    assert!(sgaps.iter().any(|g| matches!(g, crate::NativeGap::UnsupportedEntity { entity, .. } if entity == "missing_ent")));

    // 6. Stage A4 decoder-parity & truthfulness guarantees:
    //    - 3-digit `#fff` ground parses as pure white `[1.0, 1.0, 1.0]` (never dark navy fallback).
    //    - JS-only dial neutrality matches `PLAIN` (`fat: 1` neutral, `fat: 0` gap; `trail: 1.0` invalid).
    //    - Natively decoded form keys `solid`/`pinBottom` and torus-knot params `winds`/`loops` have 0 gaps.
    //    - Unread keys (`form.brush`/`dots`/`density`, `thread.loop`/`dots`, `scene.enter`/`duration`,
    //      `hold.on`/`tint`/`enter`, `runs.radial`, entity/book root typos, non-string `follows`,
    //      invalid `turn` axis, non-returning `effects`, non-array `swing`/`flows`, bad `swing.part`) all gap.
    //    - Empty `scenes: []` with an unheld JS-only entity loads natively with 0 gaps.
    let short_hex_book = serde_json::json!({
        "look": { "ground": "#fff", "fat": 1.0 },
        "entities": {
            "knot": {
                "forms": {
                    "main": {
                        "painting": { "shape": "torus knot", "dots": 64, "winds": 5, "loops": 7, "size": 0.6, "thick": 0.08 },
                        "solid": true,
                        "pinBottom": true
                    }
                }
            },
            "orb2": {
                "forms": { "main": { "painting": { "shape": "ball", "dots": 32 } } }
            },
            "ribbon": {
                "forms": { "main": { "thread": { "speed": 0.1, "color": "#fff" } } }
            }
        },
        "scenes": [{
            "name": "s1",
            "holds": {
                "knot": { "at": [0, 0], "size": 0.5, "turn": { "axis": "upright", "angle": 0.4 } },
                "orb2": { "at": [0.5, 0], "size": 0.3 },
                "ribbon": { "at": [0, 0], "size": 0.5, "follows": ["knot", "orb2"] }
            }
        }]
    });
    assert!(
        crate::native_gaps(&short_hex_book, |_| None).is_empty(),
        "valid native book had unexpected gaps: {:?}",
        crate::native_gaps(&short_hex_book, |_| None)
    );
    let mut short_hex_eng = BrushworkEngine::from_book_value(&short_hex_book, 1024).unwrap();
    short_hex_eng.step(0.0, 1.0 / 60.0, 640.0, 480.0, Some("s1"), None, false);
    assert!((short_hex_eng.params_f32()[0] - 1.0).abs() < 1e-4, "#fff R must be 1.0");
    assert!((short_hex_eng.params_f32()[1] - 1.0).abs() < 1e-4, "#fff G must be 1.0");
    assert!((short_hex_eng.params_f32()[2] - 1.0).abs() < 1e-4, "#fff B must be 1.0");

    assert!(crate::validate_native_book_style_entry("trail", &serde_json::json!(1.0)).is_err());
    assert!(crate::validate_native_book_style_entry("trail", &serde_json::json!(0.5)).is_ok());

    let decoder_mismatches = serde_json::json!({
        "camera": 1,
        "look": { "fat": 0.0 },
        "entities": {
            "e1": {
                "glwo": 1,
                "forms": {
                    "main": {
                        "painting": { "shape": "ball", "dots": 32, "bogusParam": 9 },
                        "brush": 1.2,
                        "dots": 99,
                        "density": 2.0,
                        "runs": { "by": [-1, 0], "radial": true },
                        "swing": [{ "part": "missing_part", "angle": 0.2, "duration": 2.0 }],
                        "flows": { "kind": "swell" }
                    }
                }
            },
            "t1": {
                "forms": {
                    "main": { "thread": { "speed": 0.1, "loop": true, "dots": 50 } }
                }
            }
        },
        "scenes": [{
            "name": "s1",
            "duration": 4.0,
            "enter": { "kind": "fade" },
            "holds": {
                "e1": {
                    "at": [0, 0],
                    "size": 0.5,
                    "on": "sea",
                    "tint": "#fff",
                    "follows": [{ "of": "t1", "offset": [0, 0] }],
                    "turn": { "axis": "invalid_axis", "angle": 0.5 },
                    "effects": [{ "move": [0.1, 0.0], "duration": 1.0 }]
                },
                "t1": { "at": [0, 0], "size": 0.5 }
            }
        }]
    });
    let mgaps = crate::native_gaps(&decoder_mismatches, |_| None);
    assert!(mgaps.iter().any(|g| matches!(g, crate::NativeGap::UnsupportedLookFeature { feature, .. } if feature == "book.camera")));
    assert!(mgaps.iter().any(|g| matches!(g, crate::NativeGap::UnsupportedLookFeature { feature, .. } if feature == "fat")));
    assert!(mgaps.iter().any(|g| matches!(g, crate::NativeGap::UnsupportedEntity { entity, reason } if entity == "e1" && reason.contains("glwo"))));
    assert!(mgaps.iter().any(|g| matches!(g, crate::NativeGap::UnsupportedFormFeature { feature, .. } if feature == "painting.bogusParam")));
    assert!(mgaps.iter().any(|g| matches!(g, crate::NativeGap::UnsupportedFormFeature { feature, .. } if feature == "brush")));
    assert!(mgaps.iter().any(|g| matches!(g, crate::NativeGap::UnsupportedFormFeature { feature, .. } if feature == "dots")));
    assert!(mgaps.iter().any(|g| matches!(g, crate::NativeGap::UnsupportedFormFeature { feature, .. } if feature == "density")));
    assert!(mgaps.iter().any(|g| matches!(g, crate::NativeGap::UnsupportedFormFeature { feature, .. } if feature == "runs.radial")));
    assert!(mgaps.iter().any(|g| matches!(g, crate::NativeGap::UnsupportedFormFeature { feature, .. } if feature == "swing")));
    assert!(mgaps.iter().any(|g| matches!(g, crate::NativeGap::UnsupportedFormFeature { feature, .. } if feature == "flows")));
    assert!(mgaps.iter().any(|g| matches!(g, crate::NativeGap::UnsupportedFormFeature { feature, .. } if feature == "thread.loop")));
    assert!(mgaps.iter().any(|g| matches!(g, crate::NativeGap::UnsupportedFormFeature { feature, .. } if feature == "thread.dots")));
    assert!(mgaps.iter().any(|g| matches!(g, crate::NativeGap::UnsupportedSceneFeature { feature, .. } if feature == "duration")));
    assert!(mgaps.iter().any(|g| matches!(g, crate::NativeGap::UnsupportedSceneFeature { feature, .. } if feature == "enter")));
    assert!(mgaps.iter().any(|g| matches!(g, crate::NativeGap::UnsupportedHoldFeature { feature, .. } if feature == "on")));
    assert!(mgaps.iter().any(|g| matches!(g, crate::NativeGap::UnsupportedHoldFeature { feature, .. } if feature == "tint")));
    assert!(mgaps.iter().any(|g| matches!(g, crate::NativeGap::UnsupportedHoldFeature { feature, .. } if feature == "follows")));
    assert!(mgaps.iter().any(|g| matches!(g, crate::NativeGap::UnsupportedHoldFeature { feature, .. } if feature == "turn")));
    assert!(mgaps.iter().any(|g| matches!(g, crate::NativeGap::UnsupportedHoldFeature { feature, .. } if feature == "effects")));

    let empty_scenes = serde_json::json!({
        "entities": {
            "unused_earth": { "forms": { "main": { "painting": { "shape": "earth", "dots": 32 } } } }
        },
        "scenes": []
    });
    assert!(crate::native_gaps(&empty_scenes, |_| None).is_empty());
    let empty_eng = BrushworkEngine::from_book_value(&empty_scenes, 1024).expect("empty scenes must load");
    assert_eq!(empty_eng.instance_count(), 0);

    // 7. Stage A5 decoder & parity strictness:
    //    - Corrupt DWPT asset reports MissingPainting.
    //    - 5 effects (> MAX_HOLD_EFFECTS), object effects, `wave` with `reverse`, invalid flow duration,
    //      thread with missing/self/unknown follows, non-thread follows, bad hex `"red"`, string size all gap.
    //    - Top-level raw `bg: "#fff"` sets ground to white `[1, 1, 1]`.
    let a5_bad = serde_json::json!({
        "paintings": {
            "bad_dwpt": { "format": "dwpt/v1", "asset": "assets/bad.dwpt" }
        },
        "entities": {
            "p": { "forms": { "main": { "painting": "bad_dwpt" } } },
            "bad_flow": {
                "forms": {
                    "main": {
                        "painting": { "shape": "ball", "size": "big", "colours": ["red"] },
                        "flows": [{ "kind": "wave", "reverse": true, "duration": 2.0 }]
                    }
                }
            },
            "bad_thread": { "forms": { "main": { "thread": { "speed": 0.1 } } } }
        },
        "scenes": [{
            "name": "s1",
            "holds": {
                "p": {
                    "at": [0, 0],
                    "size": 0.5,
                    "follows": ["bad_flow"],
                    "effects": [
                        { "move": [0.1, 0], "duration": 1.0, "returns": true },
                        { "move": [0.1, 0], "duration": 1.0, "returns": true },
                        { "move": [0.1, 0], "duration": 1.0, "returns": true },
                        { "move": [0.1, 0], "duration": 1.0, "returns": true },
                        { "move": [0.1, 0], "duration": 1.0, "returns": true }
                    ]
                },
                "bad_flow": { "at": [0, 0], "size": 0.5, "effects": { "move": [0.1, 0], "duration": 1.0, "returns": true } },
                "bad_thread": { "at": [0, 0], "size": 0.5, "follows": ["bad_thread", "ghost"] }
            }
        }]
    });
    let a5_gaps = crate::native_gaps(&a5_bad, |k| (k == "assets/bad.dwpt").then_some(&b"not-dwpt"[..]));
    assert!(a5_gaps.iter().any(|g| matches!(g, crate::NativeGap::MissingPainting { painting, .. } if painting.contains("corrupt dwpt"))));
    assert!(a5_gaps.iter().any(|g| matches!(g, crate::NativeGap::UnsupportedHoldFeature { hold, feature, .. } if hold == "p" && feature == "effects")));
    assert!(a5_gaps.iter().any(|g| matches!(g, crate::NativeGap::UnsupportedHoldFeature { hold, feature, .. } if hold == "p" && feature == "follows")));
    assert!(a5_gaps.iter().any(|g| matches!(g, crate::NativeGap::UnsupportedHoldFeature { hold, feature, .. } if hold == "bad_flow" && feature == "effects")));
    assert!(a5_gaps.iter().any(|g| matches!(g, crate::NativeGap::UnsupportedHoldFeature { hold, feature, .. } if hold == "bad_thread" && feature == "follows")));
    assert!(a5_gaps.iter().any(|g| matches!(g, crate::NativeGap::UnsupportedFlowOp { entity, .. } if entity == "bad_flow")));
    assert!(a5_gaps.iter().any(|g| matches!(g, crate::NativeGap::UnsupportedFormFeature { feature, .. } if feature == "painting.size")));
    assert!(a5_gaps.iter().any(|g| matches!(g, crate::NativeGap::UnsupportedFormFeature { feature, .. } if feature == "painting.colours")));

    let raw_bg_book = serde_json::json!({
        "bg": "#fff",
        "entities": { "b": { "forms": { "main": { "painting": { "shape": "ball", "dots": 32 } } } } },
        "scenes": [{ "name": "s1", "holds": { "b": { "at": [0, 0], "size": 0.5 } } }]
    });
    assert!(crate::native_gaps(&raw_bg_book, |_| None).is_empty());
    let mut raw_bg_eng = BrushworkEngine::from_book_value(&raw_bg_book, 1024).unwrap();
    raw_bg_eng.step(0.0, 1.0 / 60.0, 640.0, 480.0, Some("s1"), None, false);
    assert!((raw_bg_eng.params_f32()[0] - 1.0).abs() < 1e-4);

    // 8. Arrow decoder validation: `returns: true` arrows and short non-reach paths emit gaps,
    //    while full-width flow arrows and swirl arrows pass cleanly.
    let bad_arrows = serde_json::json!({
        "entities": {
            "ret": {
                "forms": {
                    "main": {
                        "painting": { "shape": "ball", "dots": 32 },
                        "arrows": [{ "path": [[-0.5, 0.0], [0.5, 0.0]], "speed": 0.02, "returns": true }]
                    }
                }
            },
            "short_path": {
                "forms": {
                    "main": {
                        "painting": { "shape": "ball", "dots": 32 },
                        "arrows": [{ "path": [[-0.1, 0.0], [0.1, 0.0]], "speed": 0.02 }]
                    }
                }
            },
            "good_swirl": {
                "forms": {
                    "main": {
                        "painting": { "shape": "ball", "dots": 32 },
                        "arrows": [{ "swirl": { "at": [0.0, 0.0], "size": 0.2 }, "speed": 0.04 }]
                    }
                }
            }
        },
        "scenes": [{
            "name": "s1",
            "holds": {
                "ret": { "at": [0, 0], "size": 0.5 },
                "short_path": { "at": [0, 0], "size": 0.5 },
                "good_swirl": { "at": [0, 0], "size": 0.5 }
            }
        }]
    });
    let agaps = crate::native_gaps(&bad_arrows, |_| None);
    assert!(agaps.iter().any(|g| matches!(g, crate::NativeGap::UnsupportedFormFeature { entity, feature, .. } if entity == "ret" && feature == "arrows")));
    assert!(agaps.iter().any(|g| matches!(g, crate::NativeGap::UnsupportedFormFeature { entity, feature, .. } if entity == "short_path" && feature == "arrows")));
    assert!(!agaps.iter().any(|g| matches!(g, crate::NativeGap::UnsupportedFormFeature { entity, .. } if entity == "good_swirl")));
}

#[test]
fn transactional_preview_patch_is_all_or_nothing_and_strictly_reversible() {
    let book = serde_json::json!({
        "look": { "ground": "#101420", "paper": 0.2, "glow": 0.1 },
        "entities": {
            "hero": { "forms": { "main": { "painting": { "shape": "ball", "dots": 120 } } } },
            "child": { "forms": { "main": { "painting": { "shape": "ring", "dots": 80 } } } }
        },
        "scenes": [{
            "name": "S",
            "holds": {
                "hero": {
                    "at": [0.0, 0.0],
                    "size": 0.4,
                    "depth": 0.0,
                    "children": {
                        "child": { "at": [0.2, 0.0], "size": 0.5 }
                    }
                }
            }
        }]
    });
    let mut eng = BrushworkEngine::from_book_value(&book, 4096).expect("load book");
    eng.step(0.0, 1.0 / 60.0, 640.0, 480.0, Some("S"), None, false);
    let baseline_params = eng.params_f32().to_vec();
    let baseline_count = eng.instance_count();
    assert_eq!(baseline_count, 200);

    // 1. Atomic rejection: valid `look` + unknown entity ID must mutate NOTHING.
    let err = eng
        .apply_preview_patch(&serde_json::json!({
            "look": { "paper": 0.9, "glow": 0.8 },
            "entities": { "nonexistent": { "offsetX": 0.5 } }
        }))
        .expect_err("unknown entity must fail closed");
    assert!(err.contains("unknown entity"), "unexpected err: {err}");
    assert_eq!(eng.params_f32(), baseline_params.as_slice(), "failed patch must not partially apply look");

    // 2. Valid patch updates look, caps dots, moves hero, and hides child cleanly.
    eng.apply_preview_patch(&serde_json::json!({
        "look": { "ground": "#ffffff", "paper": 0.75, "glow": 0.5 },
        "entities": {
            "hero": { "offsetX": 0.25, "scaleMul": 1.2, "depthOffset": -0.3, "dots": 50, "brush": 1.4 },
            "child": { "visible": false }
        }
    }))
    .expect("apply valid preview patch");
    eng.step(0.0, 1.0 / 60.0, 640.0, 480.0, Some("S"), None, false);
    assert!((eng.params_f32()[0] - 1.0).abs() < 1e-4, "preview ground R");
    assert!((eng.params_f32()[7] - 0.5).abs() < 1e-4, "preview glow");
    assert!((eng.params_f32()[10] - 0.75).abs() < 1e-4, "preview paper");
    assert_eq!(eng.instance_count(), 50, "dots cap + hidden child should yield exactly 50 instances");

    // 3. Hiding parent hides entire subtree.
    eng.apply_preview_patch(&serde_json::json!({
        "entities": { "hero": { "visible": false } }
    }))
    .expect("hide parent");
    eng.step(0.0, 1.0 / 60.0, 640.0, 480.0, Some("S"), None, false);
    assert_eq!(eng.instance_count(), 0, "hidden parent must hide nested child");

    // 4. `clear_preview_patch` restores exact bit-for-bit authored look & placements.
    eng.clear_preview_patch();
    eng.step(0.0, 1.0 / 60.0, 640.0, 480.0, Some("S"), None, false);
    assert_eq!(eng.params_f32(), baseline_params.as_slice());
    assert_eq!(eng.instance_count(), baseline_count);
}

#[test]
fn preview_matches_committed_book_for_coupled_look_alpha_hidden_procedural_and_parent_depth() {
    // 1. Coupled look merge: previewing `bristles: 24` over authored `grain: 0.5` must produce
    //    bit-identical `params_f32` to committing `{ "grain": 0.5, "bristles": 24 }` in `.pc`.
    let base_book = serde_json::json!({
        "name": "Parity Preview",
        "look": { "grain": 0.5, "paper": 0.25 },
        "entities": {
            "orb": {
                "dots": 48,
                "forms": { "main": { "painting": { "shape": "orb", "colours": ["#f6d365"] } } }
            },
            "ghost": {
                "dots": 32,
                "forms": { "main": { "painting": { "shape": "orb", "colours": ["#93c5fd"] } } }
            },
            "parent": {
                "dots": 24,
                "forms": { "main": { "painting": { "shape": "orb", "colours": ["#ffffff"] } } }
            },
            "child_inherited": {
                "dots": 16,
                "forms": { "main": { "painting": { "shape": "orb", "colours": ["#f97316"] } } }
            },
            "child_explicit": {
                "dots": 16,
                "forms": { "main": { "painting": { "shape": "orb", "colours": ["#34d399"] } } }
            }
        },
        "scenes": [
            {
                "name": "S0",
                "holds": {
                    "orb": { "at": [0.0, 0.0], "size": 0.3, "alpha": 0.2, "depth": 0.0 },
                    "ghost": { "at": [0.3, 0.0], "size": 0.25, "visible": false, "depth": 0.1 },
                    "parent": {
                        "at": [-0.3, 0.0],
                        "size": 0.3,
                        "depth": 0.2,
                        "children": {
                            "child_inherited": { "at": [0.1, 0.0], "size": 0.5 },
                            "child_explicit": { "at": [-0.1, 0.0], "size": 0.5, "depth": -0.5 }
                        }
                    }
                }
            },
            {
                "name": "S1",
                "holds": {
                    "orb": { "at": [0.2, 0.1], "size": 0.4, "alpha": 1.0, "depth": 0.0 }
                }
            }
        ]
    });
    let committed_book = serde_json::json!({
        "name": "Parity Preview",
        "look": { "grain": 0.5, "paper": 0.25, "bristles": 24 },
        "entities": base_book["entities"],
        "scenes": base_book["scenes"]
    });

    let mut preview_eng = BrushworkEngine::from_book_value(&base_book, 4096).unwrap();
    let mut commit_eng = BrushworkEngine::from_book_value(&committed_book, 4096).unwrap();

    preview_eng
        .apply_preview_patch(&serde_json::json!({ "look": { "bristles": 24 } }))
        .expect("apply bristles preview");
    preview_eng.step(0.0, 0.0, 640.0, 480.0, Some("S0"), None, true);
    commit_eng.step(0.0, 0.0, 640.0, 480.0, Some("S0"), None, true);
    assert_eq!(
        preview_eng.params_f32(),
        commit_eng.params_f32(),
        "preview bristles over authored grain must match committed book bit-for-bit"
    );

    // 2. Numeric overflow (`1e308` -> f32::INFINITY) is rejected fail-closed for both look & entity.
    assert!(preview_eng
        .apply_preview_patch(&serde_json::json!({ "look": { "paper": 1e308 } }))
        .is_err());
    assert!(preview_eng
        .apply_preview_patch(&serde_json::json!({ "entities": { "orb": { "offsetX": 1e308 } } }))
        .is_err());

    // 3. Showing an initially-hidden procedural entity (`ghost`) draws its synthesized dots,
    //    and lifting `alpha` 0.2 -> 1.0 (`alphaMul: 5.0`) is not capped at 0.4!
    preview_eng
        .apply_preview_patch(&serde_json::json!({
            "entities": {
                "ghost": { "visible": true },
                "orb": { "alphaMul": 5.0 }
            }
        }))
        .expect("show hidden procedural entity & lift alpha");
    preview_eng.step(0.0, 0.0, 640.0, 480.0, Some("S0"), None, true);
    let ghost_bound = preview_eng
        .entity_bounds()
        .iter()
        .find(|b| preview_eng.entity_ids()[b.entity_index as usize] == "ghost")
        .copied()
        .unwrap();
    assert_eq!(ghost_bound.visible, 1, "hidden procedural entity must render on visible:true preview");
    let orb_bound = preview_eng
        .entity_bounds()
        .iter()
        .find(|b| preview_eng.entity_ids()[b.entity_index as usize] == "orb")
        .copied()
        .unwrap();
    assert!((orb_bound.presence - 1.0).abs() < 1e-4, "alpha 0.2 * 5.0 must reach 1.0, got {}", orb_bound.presence);

    // 4. Parent depthOffset shifts child without explicit depth AND updates painter order,
    //    while leaving child with explicit depth untouched.
    preview_eng
        .apply_preview_patch(&serde_json::json!({
            "entities": { "parent": { "depthOffset": 0.6 } }
        }))
        .expect("apply parent depthOffset");
    preview_eng.step(0.0, 0.0, 640.0, 480.0, Some("S0"), None, true);
    let bounds_by_id = |eng: &BrushworkEngine, id: &str| {
        let idx = eng.entity_ids().iter().position(|e| *e == id).unwrap();
        eng.entity_bounds()[idx]
    };
    let ci = bounds_by_id(&preview_eng, "child_inherited");
    let ce = bounds_by_id(&preview_eng, "child_explicit");
    assert!((ci.depth - (0.2 - 0.005 + 0.6)).abs() < 1e-3, "inherited child depth should track parent: {}", ci.depth);
    assert!((ce.depth - (-0.5)).abs() < 1e-3, "explicit child depth must stay independent: {}", ce.depth);

    // 5. Hidden parent consumes ZERO quota so sibling keeps its full dot budget under tight cap.
    let mut tight_eng = BrushworkEngine::from_book_value(&base_book, 48).unwrap();
    tight_eng
        .apply_preview_patch(&serde_json::json!({
            "entities": { "parent": { "visible": false } }
        }))
        .expect("hide parent under tight budget");
    tight_eng.step(0.0, 0.0, 640.0, 480.0, Some("S0"), None, true);
    assert_eq!(
        tight_eng.instance_count(),
        48,
        "hiding parent must exclude children from quota so visible orb gets full 48/48 budget"
    );

    // 6. `step_between(1, 1, 1.0)` settles paused navigation immediately to scene 1 with zero scene-0 flash.
    let sum = preview_eng.step_between(0.0, 0.0, 640.0, 480.0, 1, 1, 1.0, true);
    assert_eq!(sum.scene_index, 1);
    assert_eq!(preview_eng.active_scene_index(), 1);
    assert_eq!(preview_eng.instance_count(), 48, "scene 1 has only orb (48 dots)");
}

#[test]
fn arrow_size_validation_matches_stream_decoder_and_orthogonal_highlight_flags() {
    // 1. Arrow `size` must match `stream::width_of` 1:1: `[0.5]` / `[1.5]` pass (0 gaps),
    //    while scalar `0.5` or `[-1.0]` / `[0.0]` / `[0.5, 0.5]` fail!
    let make_arrow_book = |size_val: serde_json::Value| {
        serde_json::json!({
            "entities": {
                "sky": {
                    "forms": {
                        "base": {
                            "painting": { "shape": "ball", "dots": 16 },
                            "arrows": [{
                                "swirl": { "at": [0.5, 0.5], "size": 0.4, "turns": 1.0 },
                                "speed": 0.05,
                                "size": size_val
                            }]
                        }
                    }
                }
            },
            "scenes": [{ "name": "S0", "holds": { "sky": { "of": "sky", "as": "base", "at": [0.5, 0.5], "size": 0.5 } } }]
        })
    };
    assert!(native_gaps(&make_arrow_book(serde_json::json!([0.5])), |_| None).is_empty());
    assert!(native_gaps(&make_arrow_book(serde_json::json!([1.5])), |_| None).is_empty());
    assert!(!native_gaps(&make_arrow_book(serde_json::json!(0.5)), |_| None).is_empty());
    assert!(!native_gaps(&make_arrow_book(serde_json::json!([0.0])), |_| None).is_empty());
    assert!(!native_gaps(&make_arrow_book(serde_json::json!([0.5, 1.0])), |_| None).is_empty());

    // 2. Orthogonal `highlightHide` / `highlightDim` / `highlightKeep`:
    //    - 4-level nesting all `highlightDim: true` MUST stay 0.16 (never 0.16^4!).
    //    - Ancestor user `visible: false` ALWAYS hides descendants even when child has `highlightKeep: true`!
    //    - Ancestor `highlightHide: true` hides ancestor WITHOUT hiding child with `highlightKeep: true`!
    let deep_book = serde_json::json!({
        "entities": {
            "d": { "forms": { "base": { "painting": { "shape": "ball", "dots": 12 } } } }
        },
        "scenes": [{
            "name": "S0",
            "holds": {
                "lvl0": {
                    "of": "d", "as": "base", "at": [0.5, 0.5], "size": 0.4,
                    "children": {
                        "lvl1": {
                            "of": "d", "as": "base", "at": [0.5, 0.5], "size": 0.4,
                            "children": {
                                "lvl2": {
                                    "of": "d", "as": "base", "at": [0.5, 0.5], "size": 0.4,
                                    "children": {
                                        "lvl3": { "of": "d", "as": "base", "at": [0.5, 0.5], "size": 0.4 }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }]
    });
    let mut eng = BrushworkEngine::from_book_value(&deep_book, 1024).unwrap();
    let bound = |e: &BrushworkEngine, id: &str| {
        let idx = e.entity_ids().iter().position(|x| *x == id).unwrap();
        e.entity_bounds()[idx]
    };

    // 2a. 4-level highlightDim does not compound
    eng.apply_preview_patch(&serde_json::json!({
        "entities": {
            "lvl0": { "highlightDim": true },
            "lvl1": { "highlightDim": true },
            "lvl2": { "highlightDim": true },
            "lvl3": { "highlightDim": true }
        }
    })).unwrap();
    eng.step(0.0, 0.0, 400.0, 400.0, Some("S0"), None, true);
    let b3 = bound(&eng, "lvl3");
    assert_eq!(b3.visible, 1);
    assert!((b3.presence - 0.16).abs() < 1e-3, "4-level highlightDim must stay 0.16, got {}", b3.presence);

    // 2b. Ancestor user `visible: false` hides child EVEN when child has `highlightKeep: true`
    eng.apply_preview_patch(&serde_json::json!({
        "entities": {
            "lvl0": { "visible": false, "highlightHide": true },
            "lvl1": { "highlightHide": true },
            "lvl2": { "highlightHide": true },
            "lvl3": { "highlightKeep": true }
        }
    })).unwrap();
    eng.step(0.0, 0.0, 400.0, 400.0, Some("S0"), None, true);
    assert_eq!(bound(&eng, "lvl3").visible, 0, "ancestor user visible:false must hide highlighted child");

    // 2c. Ancestor `highlightHide: true` (without user visible:false) isolates `lvl3` with `highlightKeep: true`
    eng.apply_preview_patch(&serde_json::json!({
        "entities": {
            "lvl0": { "highlightHide": true },
            "lvl1": { "highlightHide": true },
            "lvl2": { "highlightHide": true },
            "lvl3": { "highlightKeep": true }
        }
    })).unwrap();
    eng.step(0.0, 0.0, 400.0, 400.0, Some("S0"), None, true);
    assert_eq!(bound(&eng, "lvl0").visible, 0);
    assert_eq!(bound(&eng, "lvl3").visible, 1);
    assert!((bound(&eng, "lvl3").presence - 1.0).abs() < 1e-3);
}

#[test]
fn native_role_color_remapping_preserves_shading_and_preview_orthogonality() {
    let book = serde_json::json!({
        "name": "RoleRemapBook",
        "roleDefaults": { "accent": "#ffaa00", "sky": "#1040a0" },
        "paintings": {
            "p": {
                "width": 100, "height": 100,
                "palette": ["#ffaa00", "#805500", "#1040a0", "#ffffff"],
                "x": [20, 40, 60, 80],
                "y": [50, 50, 50, 50],
                "c": [0, 1, 2, 3]
            }
        },
        "entities": {
            "orb": { "forms": { "main": { "painting": "p" } } }
        },
        "scenes": [{ "name": "S0", "holds": { "orb": { "at": [0.0, 0.0], "size": 0.5 } } }]
    });
    let mut eng = BrushworkEngine::from_book_value(&book, 1024).unwrap();
    let sample_rgbs = |e: &mut BrushworkEngine| -> Vec<[u8; 3]> {
        let sum = e.step(0.0, 0.0, 400.0, 400.0, Some("S0"), None, true);
        let bytes = e.instance_bytes();
        (0..sum.instance_count)
            .map(|i| {
                let off = i * BRUSHWORK_INSTANCE_STRIDE_BYTES + 24;
                [bytes[off], bytes[off + 1], bytes[off + 2]]
            })
            .collect()
    };

    // Baseline authored colors
    let base = sample_rgbs(&mut eng);
    assert_eq!(base, vec![[255, 170, 0], [128, 85, 0], [16, 64, 160], [255, 255, 255]]);

    // Durable role override: remaps both exact `#ffaa00` AND shaded `#805500`, leaves sky & white untouched!
    eng.set_role_override("accent", Some("#00dd66")).unwrap();
    let durable = sample_rgbs(&mut eng);
    assert!(durable[0][1] > 200 && durable[0][0] < 10, "exact accent dot must remap to green, got {:?}", durable[0]);
    assert!(durable[1][1] > 90 && durable[1][1] < durable[0][1], "shaded accent dot must remap with preserved shading, got {:?}", durable[1]);
    assert_eq!(durable[2], [16, 64, 160], "unrelated sky role must stay untouched");
    assert_eq!(durable[3], [255, 255, 255], "near-white highlight must stay untouched");

    // Transactional preview role override overlays durable override cleanly, rejects bad hex atomically!
    assert!(eng.apply_preview_patch(&serde_json::json!({ "roles": { "accent": "not-a-color" } })).is_err());
    assert!(eng.apply_preview_patch(&serde_json::json!({ "roles": { "accent": "##fff" } })).is_err());
    assert!(eng.set_role_override("accent", Some("##fff")).is_err());
    assert!(eng.set_role_override("accent", Some("#00dd6680")).is_err());
    assert_eq!(sample_rgbs(&mut eng), durable, "failed preview/role patch must leave durable role remap untouched");

    eng.apply_preview_patch(&serde_json::json!({ "roles": { "accent": "#cc22ff" }, "replace": true })).unwrap();
    let previewed = sample_rgbs(&mut eng);
    assert!(previewed[0][0] > 180 && previewed[0][2] > 220 && previewed[0][1] < 60, "preview must override durable role, got {:?}", previewed[0]);

    // Clearing preview patch restores durable role override (NOT raw authored colors)!
    eng.clear_preview_patch();
    assert_eq!(sample_rgbs(&mut eng), durable, "clear_preview_patch must preserve durable role overrides");

    // Clearing durable role overrides restores exact authored colors!
    eng.clear_role_overrides();
    assert_eq!(sample_rgbs(&mut eng), base, "clear_role_overrides must restore exact authored colors");
}
