//! Full-width flow guides (`arrows` with a `path`): paint streams along the drawn curve.
//!
//! The painting is 100×100 px (aspect 1), held at `[0, 0]`, size 1, in a 960×720 viewport, so a
//! painting unit is 960 px and the painting's middle is at (480, 360): a dot painted at pixel
//! `(x, y)` rests at `(480 + (x/100 - 0.5)·960, 360 + (y/100 - 0.5)·960)`.

#![forbid(unsafe_code)]

use std::f32::consts::TAU;

use allocation_counter::measure;
use dotwork_brushwork::brushwork::{BrushworkEngine, BRUSHWORK_INSTANCE_STRIDE_BYTES};
use serde_json::{json, Value};

const UNIT: f32 = 960.0;
const CX: f32 = 480.0;
const CY: f32 = 360.0;
const AMP: f32 = 0.05;

fn book(arrows: Option<Value>, xs: &[f32], ys: &[f32]) -> Value {
    let mut form = json!({ "painting": "waves" });
    if let Some(arrows) = arrows {
        form["arrows"] = arrows;
    }
    json!({
        "paintings": { "waves": {
            "width": 100, "height": 100, "palette": ["#ffffff"], "x": xs, "y": ys
        } },
        "entities": { "sea": { "brush": 0.5, "forms": { "main": form } } },
        "scenes": [ { "name": "s", "holds": { "sea": { "as": "main", "at": [0.0, 0.0], "size": 1.0 } } } ]
    })
}

fn engine(arrows: Option<Value>, xs: &[f32], ys: &[f32]) -> BrushworkEngine {
    BrushworkEngine::from_book_value(&book(arrows, xs, ys), 1024).unwrap()
}

fn flat(speed: f32) -> Value {
    json!([{ "path": [[-0.5, 0.0], [0.5, 0.0]], "speed": speed }])
}

fn sine_points() -> Vec<[f32; 2]> {
    (0..=32)
        .map(|k| {
            let x = -0.5 + k as f32 / 32.0;
            [x, AMP * (TAU * x).sin()]
        })
        .collect()
}

fn sine(speed: f32) -> Value {
    json!([{ "path": sine_points(), "speed": speed }])
}

fn curve(x: f32) -> f32 {
    AMP * (TAU * x).sin()
}

fn curve_slope(x: f32) -> f32 {
    AMP * TAU * (TAU * x).cos()
}

/// `(tail, head)` of every instance at `time`.
fn frame(eng: &mut BrushworkEngine, time: f64) -> Vec<([f32; 2], [f32; 2])> {
    eng.step(time, 1.0 / 60.0, 960.0, 720.0, None, Some(0.0), false);
    eng.instance_bytes()
        .chunks_exact(BRUSHWORK_INSTANCE_STRIDE_BYTES)
        .map(|c| {
            let f = |o: usize| f32::from_le_bytes(c[o..o + 4].try_into().unwrap());
            ([f(0), f(4)], [f(8), f(12)])
        })
        .collect()
}

/// A head in painting units.
fn local(p: [f32; 2]) -> [f32; 2] {
    [(p[0] - CX) / UNIT, (p[1] - CY) / UNIT]
}

fn seg_len((tail, head): ([f32; 2], [f32; 2])) -> f32 {
    (head[0] - tail[0]).hypot(head[1] - tail[1])
}

#[test]
fn positive_speed_flows_right_and_keeps_height() {
    let xs = [50.0, 50.0, 50.0, 30.0];
    let ys = [50.0, 40.0, 60.0, 50.0];
    let mut eng = engine(Some(flat(0.1)), &xs, &ys);
    let rest = frame(&mut eng, 0.0);
    let later = frame(&mut eng, 1.0);
    for (r, l) in rest.iter().zip(&later) {
        let moved = l.1[0] - r.1[0];
        // 0.1 widths/s · 960 px, each dot within ±6% of the guide's pace.
        assert!((0.93 * 96.0..=1.07 * 96.0).contains(&moved), "moved {moved}");
        assert!((l.1[1] - r.1[1]).abs() < 1e-3, "a flat guide keeps the height");
        // laid along the way it goes
        assert!(l.1[0] > l.0[0] && (l.1[1] - l.0[1]).abs() < 1e-3);
    }
    // not one card: the dots go at their own (steady) paces
    let firsts: Vec<f32> = later[..3].iter().map(|l| l.1[0]).collect();
    assert!(firsts.iter().any(|&x| (x - firsts[0]).abs() > 0.5), "{firsts:?}");
}

#[test]
fn negative_speed_flows_left() {
    let mut eng = engine(Some(flat(-0.1)), &[50.0, 60.0], &[50.0, 55.0]);
    let rest = frame(&mut eng, 0.0);
    let later = frame(&mut eng, 1.0);
    for (r, l) in rest.iter().zip(&later) {
        let moved = l.1[0] - r.1[0];
        assert!((-1.07 * 96.0..=-0.93 * 96.0).contains(&moved), "moved {moved}");
        assert!(l.1[0] < l.0[0], "a leftward stroke points left");
    }
}

#[test]
fn reversed_listing_points_the_other_way() {
    let reversed = json!([{ "path": [[0.5, 0.0], [-0.5, 0.0]], "speed": 0.1 }]);
    let mut eng = engine(Some(reversed), &[50.0], &[50.0]);
    let rest = frame(&mut eng, 0.0);
    let later = frame(&mut eng, 1.0);
    assert!(later[0].1[0] < rest[0].1[0] - 80.0, "{later:?}");

    let both = json!([{ "path": [[0.5, 0.0], [-0.5, 0.0]], "speed": -0.1 }]);
    let mut eng = engine(Some(both), &[50.0], &[50.0]);
    let rest = frame(&mut eng, 0.0);
    assert!(frame(&mut eng, 1.0)[0].1[0] > rest[0].1[0] + 80.0);
}

#[test]
fn rests_exactly_where_painted_at_time_zero() {
    let xs = [10.0, 25.0, 50.0, 77.0, 99.0];
    let ys = [48.0, 47.0, 52.0, 55.0, 50.0];
    let still = frame(&mut engine(None, &xs, &ys), 0.0);
    let flowing = frame(&mut engine(Some(sine(0.042596)), &xs, &ys), 0.0);
    for (s, f) in still.iter().zip(&flowing) {
        assert_eq!(s.1, f.1, "a flowing dot starts on its painted place");
    }
}

#[test]
fn follows_the_curve_shape_at_its_painted_offset() {
    // painted 0.02 below the curve (down is +) at three places across
    let painted_x = [-0.25_f32, 0.0, 0.3];
    let xs: Vec<f32> = painted_x.iter().map(|x| (x + 0.5) * 100.0).collect();
    let ys: Vec<f32> = painted_x.iter().map(|&x| (curve(x) + 0.02 + 0.5) * 100.0).collect();
    let mut eng = engine(Some(sine(0.014631)), &xs, &ys);
    for k in 0..40 {
        let time = f64::from(k) * 1.7;
        for inst in frame(&mut eng, time) {
            let [x, y] = local(inst.1);
            assert!(on_width(x), "{x}");
            let off = y - curve(x);
            assert!((off - 0.02).abs() < 2e-3, "t {time}: off {off} at {x}");
            // laid along the curve's tangent, the way it flows
            let (dx, dy) = (inst.1[0] - inst.0[0], inst.1[1] - inst.0[1]);
            let m = curve_slope(x);
            let cos = (dx + dy * m) / (dx.hypot(dy) * 1.0_f32.hypot(m));
            assert!(cos > 0.995, "t {time}: stroke {dx},{dy} vs slope {m}");
        }
    }
}

#[test]
fn phase_is_a_function_of_time_alone() {
    let xs = [5.0, 33.0, 64.0, 95.0];
    let ys = [50.0, 46.0, 54.0, 51.0];
    let arrows = sine(-0.02533);
    let mut played = engine(Some(arrows.clone()), &xs, &ys);
    for f in 0..=240 {
        frame(&mut played, f64::from(f) / 60.0);
    }
    let mut jumped = engine(Some(arrows.clone()), &xs, &ys);
    frame(&mut jumped, 4.0);
    assert_eq!(played.instance_bytes(), jumped.instance_bytes(), "playing to 4 s = seeking to 4 s");

    // seeking back lands where a fresh start would
    frame(&mut played, 1.25);
    let mut fresh = engine(Some(arrows), &xs, &ys);
    frame(&mut fresh, 1.25);
    assert_eq!(played.instance_bytes(), fresh.instance_bytes());

    // a long session still lands on the painting, on finite strokes
    for inst in frame(&mut fresh, 1.0e6) {
        assert!(on_width(local(inst.1)[0]) && inst.0.iter().all(|v| v.is_finite()), "{inst:?}");
    }
}

fn on_width(x: f32) -> bool {
    (-0.5 - 1e-4..=0.5 + 1e-4).contains(&x)
}

#[test]
fn wraps_without_a_ribbon_and_keeps_one_steady_length() {
    let mut eng = engine(Some(sine(0.1)), &[99.0, 2.0], &[50.0, 50.0]);
    let steady = seg_len(frame(&mut eng, 0.0)[0]);
    assert!(steady >= 0.35, "always a moving stroke: {steady}");
    let mut wrapped = false;
    for f in 0..=120 {
        let insts = frame(&mut eng, f64::from(f) / 60.0);
        let [x, _] = local(insts[0].1);
        assert!(on_width(x), "{x}");
        wrapped |= x < 0.0;
        for inst in &insts {
            let len = seg_len(*inst);
            assert!(len < 20.0, "frame {f}: ribbon of {len} px");
        }
        assert!((seg_len(insts[0]) - steady).abs() < 1e-3, "frame {f}: length flickered");
    }
    assert!(wrapped, "the right-edge dot came round to the left");
    // a far seek, forward and back, leaves no stale trail either
    for t in [500.0, 3.0, 12_345.5, 0.25] {
        let inst = frame(&mut eng, t)[0];
        assert!((seg_len(inst) - steady).abs() < 1e-3, "seek {t}");
    }
}

#[test]
fn zero_speed_or_unsupported_guides_leave_paint_still() {
    let xs = [20.0, 50.0, 80.0];
    let ys = [50.0, 45.0, 55.0];
    let rest = frame(&mut engine(None, &xs, &ys), 0.0);
    let cases = [
        flat(0.0),
        json!([{ "path": [[-0.5, 0.0], [0.5, 0.0]], "speed": "fast" }]),
        // returning / swirl hybrid: declined until supported
        json!([{ "path": [[-0.5, 0.0], [0.5, 0.0]], "returns": true, "speed": 0.1 }]),
        json!([{ "path": [[-0.5, 0.0], [0.5, 0.0]], "swirl": 1.0, "speed": 0.1 }]),
        json!([{ "path": [[-0.5, 0.0], [0.2, 0.0], [0.1, 0.0], [0.5, 0.0]], "speed": 0.1 }]),
        json!([{ "path": [[-0.5, 0.0], [0.5, "low"]], "speed": 0.1 }]),
        json!([{ "path": [[-0.5, 0.0]], "speed": 0.1 }]),
        json!([{ "path": "wave", "speed": 0.1 }]),
    ];
    for arrows in cases {
        let mut eng = engine(Some(arrows.clone()), &xs, &ys);
        for t in [0.0, 5.0, 30.0] {
            let insts = frame(&mut eng, t);
            for (r, i) in rest.iter().zip(&insts) {
                assert_eq!(r.1, i.1, "{arrows}: moved at {t}");
                assert_eq!(i.0, i.1, "{arrows}: a still dot is a rest dab");
            }
        }
    }
}

#[test]
fn finite_reach_path_alone_carries_only_nearby_dabs_between_its_ends() {
    // A limited-reach path, no swirl beside it: x ∈ [-0.3, 0.3], reach 0.05.
    let arrows = json!([{ "path": [[-0.3, 0.0], [0.3, 0.0]], "reach": 0.05, "speed": 0.05 }]);
    // near (0.01 below), far (0.3 below), past the right end (x 0.45)
    let xs = [50.0, 50.0, 95.0];
    let ys = [51.0, 80.0, 50.0];
    let rest = frame(&mut engine(None, &xs, &ys), 0.0);
    let mut eng = engine(Some(arrows), &xs, &ys);
    let mut moved = false;
    for f in 0..=240 {
        let time = f64::from(f) / 10.0;
        let insts = frame(&mut eng, time);
        let [x, y] = local(insts[0].1);
        assert!((-0.3 - 1e-3..=0.3 + 1e-3).contains(&x), "t {time}: left the path's ends at {x}");
        assert!((y - 0.01).abs() < 1e-3, "t {time}: off {y}");
        moved |= (insts[0].1[0] - rest[0].1[0]).abs() > 1.0;
        for k in [1, 2] {
            assert_eq!(rest[k].1, insts[k].1, "t {time}: dab {k} beyond reach moved");
            assert_eq!(insts[k].0, insts[k].1, "t {time}: dab {k} is a rest dab");
        }
    }
    assert!(moved, "the nearby dab streams along the path");
}

#[test]
fn hold_override_moves_the_flowing_paint_with_it() {
    let mut plain = engine(Some(sine(0.042596)), &[50.0], &[50.0]);
    let mut moved = engine(Some(sine(0.042596)), &[50.0], &[50.0]);
    assert!(moved.set_entity_override(0, 1.0, 1.0, 0.1, -0.05));
    let a = frame(&mut plain, 2.5)[0];
    let b = frame(&mut moved, 2.5)[0];
    assert!((b.1[0] - a.1[0] - 96.0).abs() < 1e-2 && (b.1[1] - a.1[1] + 48.0).abs() < 1e-2);
    assert!((seg_len(a) - seg_len(b)).abs() < 1e-3);
}

#[test]
fn flowing_frames_allocate_nothing() {
    let xs: Vec<f32> = (0..64).map(|k| k as f32 * 1.5 + 2.0).collect();
    let ys: Vec<f32> = (0..64).map(|k| 45.0 + (k % 9) as f32).collect();
    let mut eng = engine(Some(sine(0.014631)), &xs, &ys);
    frame(&mut eng, 0.0);
    let allocs = measure(|| {
        for f in 0..120 {
            eng.step(f64::from(f) / 60.0, 1.0 / 60.0, 960.0, 720.0, None, Some(0.0), false);
        }
        eng.step(9_999.0, 1.0 / 60.0, 960.0, 720.0, None, Some(0.0), false);
    })
    .count_total;
    assert_eq!(allocs, 0, "flowing frames allocated {allocs} times");
}
