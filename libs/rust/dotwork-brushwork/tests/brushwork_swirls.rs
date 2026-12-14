//! Arrow swirls: an Arrow `size: [multiplier]` scales the dabs inside its eddy, and `set_swirl`
//! previews speed and width live without phase jumps or touching the authored book.

#![forbid(unsafe_code)]

use dotwork_brushwork::brushwork::{BrushworkEngine, BRUSHWORK_INSTANCE_STRIDE_BYTES};
use serde_json::{json, Value};

const TOL: f32 = 1e-3;

/// One hill held in two scenes; its form's `arrows` are given (a path may sit before the swirl).
fn book(arrows: Value) -> Value {
    json!({
        "paintings": { "study": {
            "width": 240, "height": 180, "palette": ["#ffffff"],
            "x": [120, 150, 132, 100], "y": [90, 100, 80, 96]
        } },
        "entities": { "hill": { "brush": 0.5, "forms": { "main": { "painting": "study", "arrows": arrows } } } },
        "scenes": [
            { "name": "a", "holds": { "hill": { "as": "main", "at": [0.0, 0.0], "size": 0.5, "depth": 0.1 } } },
            { "name": "b", "holds": { "hill": { "as": "main", "at": [0.0, 0.0], "size": 0.5, "depth": 0.1 } } }
        ]
    })
}

fn swirl(size: Option<Value>) -> Value {
    let mut s = json!({ "swirl": { "at": [0.0, 0.0], "size": 0.4 }, "speed": 0.02 });
    if let Some(size) = size {
        s["size"] = size;
    }
    s
}

fn engine(arrows: Value) -> BrushworkEngine {
    BrushworkEngine::from_book_value(&book(arrows), 1024).unwrap()
}

/// `(head, radius)` per instance at `time` in scene `scene`.
fn frame(eng: &mut BrushworkEngine, time: f64, scene: &str) -> Vec<([f32; 2], f32)> {
    eng.step(time, 1.0 / 60.0, 960.0, 720.0, Some(scene), None, false);
    eng.instance_bytes()
        .chunks_exact(BRUSHWORK_INSTANCE_STRIDE_BYTES)
        .map(|c| {
            let f = |o: usize| f32::from_le_bytes(c[o..o + 4].try_into().unwrap());
            ([f(8), f(12)], f(16))
        })
        .collect()
}

fn same_heads(a: &[([f32; 2], f32)], b: &[([f32; 2], f32)]) -> bool {
    a.len() == b.len()
        && a.iter().zip(b).all(|((p, _), (q, _))| (p[0] - q[0]).abs() < TOL && (p[1] - q[1]).abs() < TOL)
}

fn same(a: &[([f32; 2], f32)], b: &[([f32; 2], f32)]) -> bool {
    same_heads(a, b) && a.iter().zip(b).all(|((_, r), (_, s))| (r - s).abs() < TOL)
}

#[test]
fn constant_profile_scales_dabs_inside_and_keeps_motion() {
    let plain = frame(&mut engine(json!([swirl(None)])), 3.0, "a");
    let thin = frame(&mut engine(json!([swirl(Some(json!([0.5])))])), 3.0, "a");
    assert!(!plain.is_empty());
    assert!(same_heads(&plain, &thin), "width must not move dabs");
    // The middle dab sits at the eye: fully scaled.
    let ratio = thin[0].1 / plain[0].1;
    assert!((0.45..0.6).contains(&ratio), "middle dab ratio {ratio}");
    assert!(thin.iter().zip(&plain).all(|((_, r), (_, s))| *r <= *s + TOL));
}

#[test]
fn unsized_or_unsupported_sizes_draw_as_before() {
    let plain = frame(&mut engine(json!([swirl(None)])), 2.0, "a");
    for bad in [json!([1.0, 2.0]), json!([0.0]), json!([-1.0]), json!(["x"]), json!([]), json!(0.5)] {
        let mut eng = engine(json!([swirl(Some(bad.clone()))]));
        assert!(same(&plain, &frame(&mut eng, 2.0, "a")), "{bad}");
        assert!(!eng.set_swirl(0, "hill", 0, 0.01, 0.5, 2.0), "{bad} must not opt in");
    }
}

#[test]
fn resolves_original_arrow_index_with_interspersed_paths() {
    let path = json!({ "path": [[-0.5, 0.0], [0.5, 0.0]], "speed": 0.0 });
    let mut eng = engine(json!([path, swirl(Some(json!([1.0])))]));
    assert!(!eng.set_swirl(0, "hill", 0, 0.01, 0.5, 1.0), "index 0 is a path");
    assert!(eng.set_swirl(0, "hill", 1, 0.01, 0.5, 1.0));
}

#[test]
fn invalid_inputs_are_refused_without_mutation() {
    let mut eng = engine(json!([swirl(Some(json!([1.0])))]));
    let before = frame(&mut eng, 4.0, "a");
    let refused = [
        (5, "hill", 0, 0.01, 0.5, 4.0),
        (0, "nobody", 0, 0.01, 0.5, 4.0),
        (0, "hill", 7, 0.01, 0.5, 4.0),
        (0, "hill", 0, f64::NAN, 0.5, 4.0),
        (0, "hill", 0, f64::INFINITY, 0.5, 4.0),
        (0, "hill", 0, 0.01, 0.0, 4.0),
        (0, "hill", 0, 0.01, -1.0, 4.0),
        (0, "hill", 0, 0.01, f64::NAN, 4.0),
        (0, "hill", 0, 0.01, 1e300, 4.0),
        (0, "hill", 0, 0.01, 0.5, -1.0),
        (0, "hill", 0, 0.01, 0.5, f64::NAN),
    ];
    for (scene, id, idx, speed, width, time) in refused {
        assert!(!eng.set_swirl(scene, id, idx, speed, width, time), "{scene} {id} {idx} {speed} {width} {time}");
    }
    assert!(same(&before, &frame(&mut eng, 4.0, "a")));
}

#[test]
fn speed_edits_keep_phase_including_zero_and_reversal() {
    let mut eng = engine(json!([swirl(Some(json!([1.0])))]));
    let at5 = frame(&mut eng, 5.0, "a");

    // Stop: no jump at the edit moment, then frozen.
    assert!(eng.set_swirl(0, "hill", 0, 0.0, 1.0, 5.0));
    assert!(same(&at5, &frame(&mut eng, 5.0, "a")));
    assert!(same(&at5, &frame(&mut eng, 9.0, "a")));

    // Reverse at 9: continuous there, and one second later it unwinds to where it was at 4
    // (the frozen pose is the 5-second pose, so one reversed second steps back to 4, not on to 6).
    let at6 = frame(&mut engine(json!([swirl(Some(json!([1.0])))])), 6.0, "a");
    let at4 = frame(&mut engine(json!([swirl(Some(json!([1.0])))])), 4.0, "a");
    assert!(eng.set_swirl(0, "hill", 0, -0.02, 1.0, 9.0));
    assert!(same(&at5, &frame(&mut eng, 9.0, "a")));
    assert!(same_heads(&at4, &frame(&mut eng, 10.0, "a")));
    assert!(!same_heads(&at6, &at4));
}

#[test]
fn preview_is_shared_by_every_scene_holding_the_form() {
    let mut eng = engine(json!([swirl(Some(json!([1.0])))]));
    let a = frame(&mut eng, 3.0, "a");
    assert!(eng.set_swirl(1, "hill", 0, 0.02, 0.5, 3.0));
    let a2 = frame(&mut eng, 3.0, "a");
    let b2 = frame(&mut eng, 3.0, "b");
    assert!(same_heads(&a, &a2), "speed unchanged → no motion change");
    assert!(a2[0].1 < a[0].1 * 0.6, "width preview reaches scene a");
    assert!(same(&a2, &b2));
}

/// Two named entities built from the same form definition; `first` arrows are given.
fn twin_book(first: Value) -> Value {
    let mut b = book(first);
    b["entities"]["twin"] = json!({ "brush": 0.5, "forms": { "main": {
        "painting": "study", "arrows": [swirl(Some(json!([1.0])))]
    } } });
    b["scenes"][0]["holds"]["twin"] =
        json!({ "as": "main", "at": [0.3, 0.0], "size": 0.5, "depth": 0.2 });
    b
}

#[test]
fn editing_one_instance_leaves_a_twin_from_the_same_definition_alone() {
    let twins = |first| BrushworkEngine::from_book_value(&twin_book(first), 1024).unwrap();
    let mut eng = twins(json!([swirl(Some(json!([1.0])))]));
    let before = frame(&mut eng, 3.0, "a");
    assert!(eng.set_swirl(0, "hill", 0, 0.02, 0.5, 3.0));
    let after = frame(&mut eng, 3.0, "a");
    // Reference: only `hill` authored thin, `twin` at its original width.
    let expected = frame(&mut twins(json!([swirl(Some(json!([0.5])))])), 3.0, "a");
    assert!(!same(&before, &after), "edit must reach hill");
    assert!(same(&expected, &after), "twin must keep its authored swirl");
}

// ── Swirl paths: ordinary dots near a signed `Arrow(reach, swirl: { at, size, turns, inward })`
// follow the drawn spiral of `particle-shapes/src/drawn-line.js` `spiral()`:
// `r = size * (inward ? 1 - 0.85 f : 0.15 + 0.85 f)`, `a = TAU * turns * f`,
// point `at + r * (cos a, -sin a)` (y down). Checks are geometric, not tied to one formula.

const EYE: [f32; 2] = [-0.25, 0.0];
const SPIRAL: f32 = 0.2;
const REACH: f32 = 0.05;
/// Far outside any eddy (> size * 1.4 from the eye, nowhere near the path).
const FAR: [f32; 2] = [0.45, 0.33];

/// The `spiral()` point at fraction `f`.
fn spiral_at(eye: [f32; 2], size: f32, turns: f32, inward: bool, f: f32) -> [f32; 2] {
    let r = size * if inward { 1.0 - 0.85 * f } else { 0.15 + 0.85 * f };
    let a = std::f32::consts::TAU * turns * f;
    [eye[0] + r * a.cos(), eye[1] - r * a.sin()]
}

/// Nearest fraction along a 1-turn spiral to `p`, and the distance to it (local units).
fn nearest_on_spiral(eye: [f32; 2], inward: bool, p: [f32; 2]) -> (f32, f32) {
    (0..=2000)
        .map(|k| {
            let f = k as f32 / 2000.0;
            let q = spiral_at(eye, SPIRAL, 1.0, inward, f);
            (f, len(sub(q, p)))
        })
        .fold((0.0, f32::MAX), |best, c| if c.1 < best.1 { c } else { best })
}

/// One painting whose dots sit at the given form-local points (`ux`, `uy * aspect`).
fn path_book(dots: &[[f32; 2]], arrows: Value) -> Value {
    let (w, h) = (240.0_f32, 180.0_f32);
    let aspect = h / w;
    let xs: Vec<f32> = dots.iter().map(|d| (d[0] + 0.5) * w).collect();
    let ys: Vec<f32> = dots.iter().map(|d| (d[1] / aspect + 0.5) * h).collect();
    let mut b = book(arrows);
    b["paintings"]["study"] = json!({ "width": w, "height": h, "palette": ["#ffffff"], "x": xs, "y": ys });
    b
}

fn path_engine(dots: &[[f32; 2]], arrows: Value) -> BrushworkEngine {
    BrushworkEngine::from_book_value(&path_book(dots, arrows), 1024).unwrap()
}

fn spiral_arrow(eye: [f32; 2], speed: f32, inward: bool) -> Value {
    json!({ "reach": REACH, "speed": speed, "swirl": { "at": eye, "size": SPIRAL, "turns": 1.0, "inward": inward } })
}

struct Inst {
    tail: [f32; 2],
    head: [f32; 2],
    alpha: u8,
}

fn step(eng: &mut BrushworkEngine, time: f64) -> Vec<Inst> {
    eng.step(time, 1.0 / 60.0, 960.0, 720.0, Some("a"), None, false);
    eng.instance_bytes()
        .chunks_exact(BRUSHWORK_INSTANCE_STRIDE_BYTES)
        .map(|c| {
            let f = |o: usize| f32::from_le_bytes(c[o..o + 4].try_into().unwrap());
            Inst { tail: [f(0), f(4)], head: [f(8), f(12)], alpha: c[27] }
        })
        .collect()
}

/// Screen ↔ local map (uniform scale + offset), measured from an arrowless twin of the book.
struct Map {
    k: f32,
    origin: [f32; 2],
}

impl Map {
    fn of(dots: &[[f32; 2]]) -> Map {
        let s = step(&mut path_engine(dots, json!([])), 0.0);
        let k = (s[1].head[0] - s[0].head[0]) / (dots[1][0] - dots[0][0]);
        let ky = (s[1].head[1] - s[0].head[1]) / (dots[1][1] - dots[0][1]);
        assert!(k > 0.0 && (k - ky).abs() < 1e-2 * k, "uniform, y-down map: {k} {ky}");
        Map { k, origin: [s[0].head[0] - dots[0][0] * k, s[0].head[1] - dots[0][1] * k] }
    }
    fn local(&self, p: [f32; 2]) -> [f32; 2] {
        [(p[0] - self.origin[0]) / self.k, (p[1] - self.origin[1]) / self.k]
    }
}

fn sub(a: [f32; 2], b: [f32; 2]) -> [f32; 2] {
    [a[0] - b[0], a[1] - b[1]]
}
fn dot(a: [f32; 2], b: [f32; 2]) -> f32 {
    a[0] * b[0] + a[1] * b[1]
}
fn cross(a: [f32; 2], b: [f32; 2]) -> f32 {
    a[0] * b[1] - a[1] * b[0]
}
fn len(a: [f32; 2]) -> f32 {
    a[0].hypot(a[1])
}

/// A dot sitting mid-path (f = 0.5) on a 1-turn spiral, and one far outside.
fn mid_dots(inward: bool) -> [[f32; 2]; 2] {
    [spiral_at(EYE, SPIRAL, 1.0, inward, 0.5), FAR]
}

/// Steps the first dot for 0.25 s at 60 Hz from t = 1: its local heads, plus each frame's
/// (tail → head, head step) in pixels.
fn ride(arrows: Value, dots: &[[f32; 2]]) -> (Vec<[f32; 2]>, Vec<([f32; 2], [f32; 2])>) {
    let map = Map::of(dots);
    let mut eng = path_engine(dots, arrows);
    let (mut heads, mut strokes, mut last) = (Vec::new(), Vec::new(), None);
    for n in 0..=15 {
        let s = step(&mut eng, 1.0 + n as f64 / 60.0);
        let head = s[0].head;
        if let Some(prev) = last {
            strokes.push((sub(head, s[0].tail), sub(head, prev)));
        }
        last = Some(head);
        heads.push(map.local(head));
    }
    (heads, strokes)
}

/// A mid-path dot rides the drawn spiral at `speed`, nearing the eye iff `toward_eye`.
fn assert_rides(inward: bool, speed: f32, toward_eye: bool) {
    let dots = mid_dots(inward);
    let (heads, strokes) = ride(json!([spiral_arrow(EYE, speed, inward)]), &dots);

    // Stays on the actual drawn spiral (within reach), near the middle of the path.
    for h in &heads {
        let (f, d) = nearest_on_spiral(EYE, inward, *h);
        assert!(d <= REACH, "head {h:?} left the spiral by {d}");
        assert!((0.2..0.8).contains(&f), "mid-path dot ran to f={f}");
    }

    // Distance to the eye moves the right way, and the dot really moved.
    let (first, last) = (heads[0], heads[heads.len() - 1]);
    let travel = sub(last, first);
    let (d0, d1) = (len(sub(first, EYE)), len(sub(last, EYE)));
    assert!(len(travel) > 1e-4, "dot must travel along the path");
    assert_eq!(d1 < d0, toward_eye, "distance to eye {d0} → {d1} (inward {inward}, speed {speed})");

    // Positive speed runs the path forward (f increasing), along its tangent.
    let (fa, _) = nearest_on_spiral(EYE, inward, first);
    let (fb, _) = nearest_on_spiral(EYE, inward, last);
    assert_eq!(fb > fa, speed > 0.0, "path direction f {fa} → {fb}");
    let tangent = sub(spiral_at(EYE, SPIRAL, 1.0, inward, 0.51), spiral_at(EYE, SPIRAL, 1.0, inward, 0.49));
    assert_eq!(dot(travel, tangent) > 0.0, speed > 0.0, "travel {travel:?} vs tangent {tangent:?}");
    // `spiral()` draws `at + r (cos a, -sin a)`: forward is counter-clockwise on a y-down screen.
    assert_eq!(cross(sub(first, EYE), travel) < 0.0, speed > 0.0, "y-down orientation");

    // Each 60 Hz frame lays a visible stroke along the motion, even when the step is subpixel.
    for (stroke, step_px) in &strokes {
        assert!(len(*stroke) > 0.35, "stroke must not collapse to a dab: {stroke:?}");
        let along = dot(*stroke, travel) / (len(*stroke) * len(travel));
        assert!(along > 0.7, "tail → head {stroke:?} must follow travel {travel:?}");
        if len(*step_px) > 1e-3 {
            assert!(dot(*step_px, *stroke) > 0.0, "stroke points the way the head stepped");
        }
    }
}

#[test]
fn inward_spiral_dot_nears_the_eye_along_the_drawn_path() {
    assert_rides(true, 0.01, true);
}

#[test]
fn outward_spiral_dot_leaves_the_eye_along_the_drawn_path() {
    assert_rides(false, 0.01, false);
}

#[test]
fn negative_speed_reverses_travel_on_the_same_path() {
    assert_rides(true, -0.01, false);
    assert_rides(false, -0.01, true);
}

#[test]
fn subpixel_60hz_steps_still_draw_tangent_strokes() {
    let slow = 0.002;
    let (_, strokes) = ride(json!([spiral_arrow(EYE, slow, true)]), &mid_dots(true));
    assert!(strokes.iter().all(|(_, s)| len(*s) < 1.0), "setup: every 60 Hz step is subpixel");
    assert_rides(true, slow, true);
    assert_rides(true, -slow, false);
}

#[test]
fn dots_outside_reach_are_untouched() {
    let dots = mid_dots(true);
    let mut plain = path_engine(&dots, json!([]));
    let mut swirled = path_engine(&dots, json!([spiral_arrow(EYE, 0.02, true)]));
    for n in 0..30 {
        let t = 2.0 + n as f64 / 60.0;
        let (p, s) = (step(&mut plain, t), step(&mut swirled, t));
        assert!(len(sub(p[1].head, s[1].head)) < TOL, "far dot moved at {t}");
        assert_eq!(p[1].alpha, s[1].alpha, "far dot faded at {t}");
    }
}

#[test]
fn overlapping_swirls_move_a_dot_by_the_nearest_path_only() {
    // A runs inward through the dot; B runs outward alongside, within reach but farther away.
    let eye_b = [EYE[0], EYE[1] + 0.02];
    let dots = mid_dots(true);
    let (_, near_b) = nearest_on_spiral(eye_b, false, dots[0]);
    assert!(near_b > 0.005 && near_b < REACH, "setup: B overlaps the dot ({near_b})");

    let a = spiral_arrow(EYE, 0.01, true);
    let b = spiral_arrow(eye_b, 0.01, false);
    let (alone, _) = ride(json!([a.clone()]), &dots);
    for arrows in [json!([a.clone(), b.clone()]), json!([b, a])] {
        let (both, _) = ride(arrows, &dots);
        for (x, y) in alone.iter().zip(&both) {
            assert!(len(sub(*x, *y)) < 1e-4, "farther B must not move a dot on A: {x:?} vs {y:?}");
        }
    }
}

#[test]
fn dots_fade_around_the_wrap_instead_of_popping() {
    // Start near the inner end so the dot runs off the end and wraps back to the start.
    let dots = [spiral_at(EYE, SPIRAL, 1.0, true, 0.9), FAR];
    let map = Map::of(&dots);
    let full = step(&mut path_engine(&dots, json!([])), 0.0)[0].alpha;
    let mut eng = path_engine(&dots, json!([spiral_arrow(EYE, 0.1, true)]));
    let jump_px = 0.5 * SPIRAL * map.k;
    let (mut last, mut wraps): (Option<Inst>, u32) = (None, 0);
    for n in 0..3600 {
        let now = step(&mut eng, n as f64 / 60.0).swap_remove(0);
        if let Some(prev) = &last {
            if len(sub(now.head, prev.head)) > jump_px {
                wraps += 1;
                let worst = prev.alpha.max(now.alpha);
                assert!(u32::from(worst) * 4 <= u32::from(full), "wrap pops at alpha {worst}/{full}");
            }
        }
        last = Some(now);
    }
    assert!(wraps > 0, "setup: the dot must wrap within a minute");
}
