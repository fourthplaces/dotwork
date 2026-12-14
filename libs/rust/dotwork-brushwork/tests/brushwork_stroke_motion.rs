//! Authored per-stroke poses (`strokes`) and their dab drift.
//!
//! The viewport is 960×720, so one page unit is 400 px at hold size 1 and a row's radius is in
//! output pixels.

#![forbid(unsafe_code)]

use std::f64::consts::TAU;

use allocation_counter::measure;
use dotwork_brushwork::brushwork::{BrushworkEngine, BRUSHWORK_INSTANCE_STRIDE_BYTES};
use serde_json::{json, Value};

const HOLD_SIZE: f32 = 0.5;
const HOLD_DEPTH: f32 = 0.1;
/// Pixels per page unit at this viewport and hold size.
const PAGE_PX: f32 = 400.0 * HOLD_SIZE;

/// Three marks: hair thin, middling, and broad with a said `long`.
const ROWS: [[f32; 13]; 3] = [
    [
        -0.1, 0.02, 0.0, 0.0, 0.8, 0.05, 200.0, 100.0, 50.0, 1.0, 0.25, 0.0, 1.0,
    ],
    [
        0.42, 0.21, 0.4, 0.3, 2.0, 0.0, 1.0, 2.0, 3.0, 1.0, 0.5, 0.0, 1.0,
    ],
    [
        0.3, -0.25, 0.36, -0.2, 9.0, -0.02, 10.0, 20.0, 30.0, 0.5, 0.75, 0.12, 1.0,
    ],
];
/// Where each row's drift weight sits in `rows()`.
const WEIGHT: [usize; 3] = [12, 25, 38];

fn rows() -> Vec<f32> {
    ROWS.concat()
}

fn book(strokes: Option<Value>) -> Value {
    let mut painting = json!({
        "width": 240, "height": 180, "palette": ["#ffffff"],
        "x": [120, 160, 156], "y": [90, 120, 70]
    });
    if let Some(strokes) = strokes {
        painting["strokes"] = strokes;
    }
    json!({
        "paintings": { "study": painting },
        "entities": { "hill": { "brush": 0.5, "forms": { "main": { "painting": "study" } } } },
        "scenes": [ { "name": "s", "holds": {
            "hill": { "as": "main", "at": [0.0, 0.0], "size": HOLD_SIZE, "depth": HOLD_DEPTH }
        } } ]
    })
}

fn engine(strokes: Option<Value>) -> BrushworkEngine {
    BrushworkEngine::from_book_value(&book(strokes), 1024).unwrap()
}

fn step(eng: &mut BrushworkEngine, time: f64) {
    eng.step(time, 1.0 / 60.0, 960.0, 720.0, None, Some(0.0), false);
}

#[derive(Debug, Clone, Copy)]
struct Instance {
    tail: [f32; 2],
    head: [f32; 2],
    radius: f32,
    depth: f32,
    rgba: [u8; 4],
}

fn frame_at(eng: &mut BrushworkEngine, time: f64) -> Vec<Instance> {
    step(eng, time);
    eng.instance_bytes()
        .chunks_exact(BRUSHWORK_INSTANCE_STRIDE_BYTES)
        .map(|c| {
            let f = |o: usize| f32::from_le_bytes(c[o..o + 4].try_into().unwrap());
            Instance {
                tail: [f(0), f(4)],
                head: [f(8), f(12)],
                radius: f(16),
                depth: f(20),
                rgba: c[24..28].try_into().unwrap(),
            }
        })
        .collect()
}

/// Where a page place lands on the viewport.
fn on_screen(x: f32, y: f32) -> [f32; 2] {
    [480.0 + x * PAGE_PX, 360.0 + y * PAGE_PX]
}

fn near(got: [f32; 2], want: [f32; 2], what: &str) {
    assert!(
        (got[0] - want[0]).abs() < 1e-3 && (got[1] - want[1]).abs() < 1e-3,
        "{what}: got {got:?}, want {want:?}"
    );
}

#[test]
fn authored_rows_set_head_tail_radius_depth_and_ink() {
    let mut eng = engine(Some(json!(rows())));
    eng.set_stroke_controls(0.0, 1.0, 1.0);
    let got = frame_at(&mut eng, 3.0);
    assert_eq!(got.len(), 3);
    for (mark, row) in got.iter().zip(ROWS) {
        near(mark.tail, on_screen(row[0], row[1]), "tail");
        near(mark.head, on_screen(row[2], row[3]), "head");
        assert!((mark.radius - row[4]).abs() < 1e-5);
        assert!((mark.depth - (HOLD_DEPTH + row[5])).abs() < 1e-6);
    }
    assert_eq!(got[0].rgba, [200, 100, 50, 255]);
    assert_eq!(got[2].rgba, [10, 20, 30, 128]);

    let bounds = eng.entity_bounds()[0];
    assert!(bounds.min_x <= got[0].tail[0] - got[0].radius + 1e-3);
    assert!(bounds.max_x >= got[1].tail[0] + got[1].radius - 1e-3);

    // Half as wide a page halves the radius.
    eng.step(3.0, 1.0 / 60.0, 480.0, 360.0, None, Some(0.0), false);
    let radius = f32::from_le_bytes(eng.instance_bytes()[16..20].try_into().unwrap());
    assert!((radius - 0.4).abs() < 1e-5);
}

#[test]
fn a_live_pose_moves_both_ends_on_the_next_frame_without_ribboning() {
    let mut eng = engine(Some(json!(rows())));
    eng.set_stroke_controls(0.0, 1.0, 1.0);
    let before = frame_at(&mut eng, 1.0);

    let mut moved = rows();
    for row in moved.chunks_exact_mut(13) {
        row[0] += 0.24;
        row[2] += 0.24;
        row[1] -= 0.12;
        row[3] -= 0.12;
    }
    eng.set_stroke_pose("study", &moved).unwrap();
    let after = frame_at(&mut eng, 1.0 + 1.0 / 60.0);

    let shift = [0.24 * PAGE_PX, -0.12 * PAGE_PX];
    for (a, b) in before.iter().zip(&after) {
        near(b.head, [a.head[0] + shift[0], a.head[1] + shift[1]], "head");
        near(b.tail, [a.tail[0] + shift[0], a.tail[1] + shift[1]], "tail");
    }
}

/// `drift.js` with period 36, seed 17, gain 0.8 and stable keys, said over again for one row at
/// default controls: the move in page units.
fn drift_js(seconds: f64, row: &[f32; 13]) -> [f64; 2] {
    fn hash(from: u32, s: u32) -> f64 {
        let mut h =
            (from ^ 0x9e37_79b9).wrapping_mul(0x85eb_ca6b) ^ (s + 1).wrapping_mul(0xc2b2_ae35);
        h = (h ^ (h >> 16)).wrapping_mul(0x7feb_352d);
        h = (h ^ (h >> 15)).wrapping_mul(0x846c_a68b);
        f64::from(h ^ (h >> 16)) / 4_294_967_296.0
    }
    let px = 0.0025_f64;
    let [x0, y0, x2, y2] = [row[0], row[1], row[2], row[3]].map(f64::from);
    let from = row[10].to_bits();
    let cycles = 4.0 + (hash(from, 86) * 4.0).floor().min(3.0);
    let a = hash(from, 87) * TAU;
    let hand = if hash(from, 88) < 0.5 { -1.0 } else { 1.0 };
    let offset = (hash(from, 89) - 0.5) * 0.5;

    let (tx, ty) = (x2 - x0, y2 - y0);
    let t2 = tx * tx + ty * ty;
    let width = f64::from(row[4]) * 2.0;
    let long = f64::from(row[11]);
    let length = if long > 0.0 { long } else { t2.sqrt() } / px;
    let wr = ((width - 7.0) / 6.0).max(0.0);
    let lr = ((length - 40.0) / 60.0).max(0.0);
    let amp = (0.5 / 0.55) * 0.8 * px * (0.5 + 0.5 / (1.0 + wr * wr + lr * lr));

    let wt = TAU / 36.0 * seconds.rem_euclid(36.0);
    let (cx, cy) = ((x0 + x2) * 0.5 / px, (y0 + y2) * 0.5 / px);
    let p1 = 0.0042 * cx + 0.0029 * cy + offset;
    let p2 = 0.0031 * cy - 0.0055 * cx;
    let mut dx = 0.42 * (2.0 * wt + p1).cos() + 0.13 * (p2 - 3.0 * wt).cos();
    let mut dy = 0.42 * (2.0 * wt + p1).sin() + 0.13 * (p2 - 3.0 * wt).sin();

    let vc = (cycles * wt + a).cos();
    let vs = hand * (cycles * wt + a).sin();
    let thin = ((6.0 - width) * 0.25).clamp(0.0, 1.0);
    let m = 0.29 + 0.01 * thin;
    let q = (0.06 + 0.07 * thin) / (t2 + (1.5 * px) * (1.5 * px));
    let (cc, ss) = (q * (tx * tx - ty * ty), q * 2.0 * tx * ty);
    dx += (m + cc) * vc + ss * vs;
    dy += ss * vc + (m - cc) * vs;
    [dx * amp, dy * amp]
}

#[test]
fn dab_drift_follows_drift_js_and_moves_both_ends_alike() {
    let mut still = engine(Some(json!(rows())));
    still.set_stroke_controls(0.0, 1.0, 1.0);
    let mut live = engine(Some(json!(rows())));

    for time in [0.0, 0.7, 5.25, 17.0, 35.9, 41.5, -3.0] {
        let rest = frame_at(&mut still, time);
        let got = frame_at(&mut live, time);
        for (k, row) in ROWS.iter().enumerate() {
            let want = drift_js(time, row);
            let head = [0, 1].map(|i| f64::from(got[k].head[i] - rest[k].head[i]));
            let tail = [0, 1].map(|i| f64::from(got[k].tail[i] - rest[k].tail[i]));
            for i in 0..2 {
                let page = head[i] / f64::from(PAGE_PX);
                assert!(
                    (page - want[i]).abs() < 2e-6,
                    "t={time} mark {k} axis {i}: got {page}, want {}",
                    want[i]
                );
                assert!(
                    (head[i] - tail[i]).abs() < 2e-4,
                    "t={time} mark {k}: ends moved apart ({head:?} vs {tail:?})"
                );
            }
        }
    }
}

#[test]
fn drift_holds_when_paused_and_loops_every_36_seconds() {
    let mut eng = engine(Some(json!(rows())));
    step(&mut eng, 5.0);
    let first = eng.instance_bytes().to_vec();
    step(&mut eng, 5.0);
    assert_eq!(eng.instance_bytes(), first.as_slice(), "paused");
    step(&mut eng, 9.0);
    assert_ne!(eng.instance_bytes(), first.as_slice(), "playing");
    step(&mut eng, 41.0);
    assert_eq!(eng.instance_bytes(), first.as_slice(), "one loop on");
}

#[test]
fn a_mark_keeps_its_motion_by_key_across_rows() {
    let mut eng = engine(Some(json!(rows())));
    let before = frame_at(&mut eng, 4.0);
    let swapped = [ROWS[2], ROWS[1], ROWS[0]].concat();
    eng.set_stroke_pose("study", &swapped).unwrap();
    let after = frame_at(&mut eng, 4.0);
    assert_eq!(before[0].head, after[2].head);
    assert_eq!(before[2].head, after[0].head);
}

#[test]
fn controls_scale_length_and_size_and_non_finite_ones_are_default() {
    let mut eng = engine(Some(json!(rows())));
    let plain = frame_at(&mut eng, 2.0);
    eng.set_stroke_controls(f32::NAN, f32::INFINITY, f32::NEG_INFINITY);
    let defaulted = frame_at(&mut eng, 2.0);
    for (a, b) in plain.iter().zip(&defaulted) {
        assert_eq!((a.tail, a.head, a.radius), (b.tail, b.head, b.radius));
    }

    eng.set_stroke_controls(0.0, 2.0, 0.5);
    for (mark, row) in frame_at(&mut eng, 2.0).iter().zip(ROWS) {
        near(mark.head, on_screen(row[2], row[3]), "head stays");
        let tail = on_screen(2.0 * row[0] - row[2], 2.0 * row[1] - row[3]);
        near(mark.tail, tail, "twice as long");
        assert!((mark.radius - row[4] * 0.5).abs() < 1e-5);
    }
}

#[test]
fn length_and_size_leave_the_drifting_head_where_it_was() {
    let mut eng = engine(Some(json!(rows())));
    let plain = frame_at(&mut eng, 2.0);
    eng.set_stroke_controls(1.0, 3.0, 0.25);
    let scaled = frame_at(&mut eng, 2.0);
    for (a, b) in plain.iter().zip(&scaled) {
        assert_eq!(a.head, b.head);
        let tail = [0, 1].map(|i| a.head[i] + 3.0 * (a.tail[i] - a.head[i]));
        near(b.tail, tail, "three times as long");
        assert!((b.radius - a.radius * 0.25).abs() < 1e-5);
    }
}

#[test]
fn a_drift_weight_pins_a_dot_and_may_change_by_pose() {
    let mut still = engine(Some(json!(rows())));
    still.set_stroke_controls(0.0, 1.0, 1.0);
    let rest = frame_at(&mut still, 5.25);
    let whole = frame_at(&mut engine(Some(json!(rows()))), 5.25);

    let mut pose = rows();
    pose[WEIGHT[0]] = 0.0;
    let mut eng = engine(Some(json!(pose)));
    let got = frame_at(&mut eng, 5.25);
    assert_eq!((got[0].head, got[0].tail), (rest[0].head, rest[0].tail));
    assert_ne!(got[1].head, rest[1].head, "its neighbour moves");
    assert_eq!(got[1].head, whole[1].head);

    // Out of 0..1 is held to it, and half is half the way.
    pose[WEIGHT[0]] = 7.0;
    pose[WEIGHT[1]] = -3.0;
    pose[WEIGHT[2]] = 0.5;
    eng.set_stroke_pose("study", &pose).unwrap();
    let got = frame_at(&mut eng, 5.25);
    assert_eq!(got[0].head, whole[0].head);
    assert_eq!((got[1].head, got[1].tail), (rest[1].head, rest[1].tail));
    let half = [0, 1].map(|i| 0.5 * (rest[2].head[i] + whole[2].head[i]));
    near(got[2].head, half, "half drift");
}

#[test]
fn spatial_numbers_past_reach_are_refused_and_those_within_stay_finite() {
    let mut eng = engine(Some(json!(rows())));
    for field in [0, 1, 2, 3, 4, 5, 11] {
        for value in [f32::MAX, -f32::MAX, 2e9] {
            let mut bad = rows();
            bad[field] = value;
            assert!(
                eng.set_stroke_pose("study", &bad).is_err(),
                "{field} {value}"
            );
            assert!(BrushworkEngine::from_book_value(&book(Some(json!(bad))), 1024).is_err());
        }
    }

    let mut far = rows();
    far[..6].copy_from_slice(&[-1e9, -1e9, 1e9, 1e9, 1e9, 1e9]);
    far[11] = 1e9;
    eng.set_stroke_pose("study", &far).unwrap();
    eng.set_stroke_controls(2.0, 4.0, 4.0);
    let mark = frame_at(&mut eng, 2.0)[0];
    let out = [mark.tail[0], mark.tail[1], mark.head[0], mark.head[1]];
    assert!(out.iter().all(|v| v.is_finite()), "{mark:?}");
    assert!(
        mark.radius.is_finite() && mark.depth.is_finite(),
        "{mark:?}"
    );
}

#[test]
fn invalid_strokes_are_refused_whole() {
    let mut text = json!(rows());
    text[5] = json!("x");
    let mut huge = json!(rows());
    huge[13] = json!(1e39);
    let short = json!(rows()[..13]);
    // Twelve numbers a row, without the drift weight, are not a shape that was ever shipped.
    let twelve: Vec<f32> = ROWS.iter().flat_map(|row| row[..12].to_vec()).collect();
    for bad in [short, json!(twelve), json!({}), text, huge] {
        assert!(
            BrushworkEngine::from_book_value(&book(Some(bad.clone())), 1024).is_err(),
            "{bad}"
        );
    }

    let mut eng = engine(Some(json!(rows())));
    step(&mut eng, 2.0);
    let kept = eng.instance_bytes().to_vec();

    let mut changed = rows();
    changed[0] += 0.5;
    assert!(eng.set_stroke_pose("study", &changed[..38]).is_err());
    assert!(eng.set_stroke_pose("study", &changed[..36]).is_err());
    assert!(eng.set_stroke_pose("elsewhere", &changed).is_err());
    for bad in [f32::NAN, f32::INFINITY] {
        changed[WEIGHT[2]] = bad;
        assert!(eng.set_stroke_pose("study", &changed).is_err());
    }
    step(&mut eng, 2.0);
    assert_eq!(eng.instance_bytes(), kept.as_slice(), "no partial update");
}

#[test]
fn books_without_strokes_take_no_pose_and_ignore_controls() {
    let mut plain = engine(None);
    let mut adjusted = engine(None);
    adjusted.set_stroke_controls(2.0, 3.0, 4.0);
    assert!(adjusted.set_stroke_pose("study", &rows()).is_err());
    for time in [0.0, 1.0 / 60.0, 7.0] {
        step(&mut plain, time);
        step(&mut adjusted, time);
        assert_eq!(plain.instance_bytes(), adjusted.instance_bytes());
    }
}

#[test]
fn live_poses_and_steps_allocate_nothing() {
    let mut eng = engine(Some(json!(rows())));
    let mut pose = rows();
    let allocs = measure(|| {
        for f in 0..120 {
            pose[0] += 0.001;
            pose[10] = f as f32 / 120.0;
            eng.set_stroke_pose("study", &pose).unwrap();
            eng.set_stroke_controls(1.0, 1.2, 0.9);
            step(&mut eng, f64::from(f) / 60.0);
        }
    })
    .count_total;
    assert_eq!(allocs, 0, "120 posed frames allocated {allocs} times");
    assert_eq!(eng.instance_count(), 3);
}
