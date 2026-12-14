//! Long guided dabs bend: a moving stroke (`seg_len >= 0.35`) carries its signed tail bend in
//! `brush.y` (byte 29) as `round(128 + 127·clamp(0.5·κ·seg_len²/radius, -1, 1))`, in units of the
//! rendered radius (`brushwork_strokes.wgsl`). 128 is straight; resting dabs keep their painted angle.
//!
//! Same frame as `brushwork_paths.rs`: a 100×100 painting in a 960×720 viewport, 960 px a unit.

#![forbid(unsafe_code)]

use dotwork_brushwork::brushwork::{BrushworkEngine, BRUSHWORK_INSTANCE_STRIDE_BYTES};
use serde_json::{json, Value};

const UNIT: f32 = 960.0;
const CX: f32 = 480.0;

/// One dot at the painting's middle (on both guides), thick (`s`) so the bend is many bytes.
fn engine(arrows: Option<Value>, rl: f32, angle: f32) -> BrushworkEngine {
    let mut form = json!({ "painting": "p" });
    if let Some(arrows) = arrows {
        form["arrows"] = arrows;
    }
    let book = json!({
        "paintings": { "p": {
            "width": 100, "height": 100, "palette": ["#ffffff"],
            "x": [50.0], "y": [50.0], "rl": [rl], "a": [angle], "s": [8.0]
        } },
        "entities": { "e": { "brush": 0.5, "forms": { "main": form } } },
        "scenes": [ { "name": "s", "holds": { "e": { "as": "main", "at": [0.0, 0.0], "size": 1.0 } } } ]
    });
    BrushworkEngine::from_book_value(&book, 64).unwrap()
}

/// Full-width `y = x²` (down is +), flowing at `speed`.
fn parabola(speed: f32) -> Value {
    let pts: Vec<[f32; 2]> = (0..=64).map(|k| -0.5 + k as f32 / 64.0).map(|x| [x, x * x]).collect();
    json!([{ "path": pts, "speed": speed }])
}

fn straight(speed: f32) -> Value {
    json!([{ "path": [[-0.5, 0.0], [0.5, 0.0]], "speed": speed }])
}

struct Stroke {
    p0: [f32; 2],
    p1: [f32; 2],
    radius: f32,
    bend_px_val: f32,
    rest_angle: u8,
}

impl Stroke {
    fn seg_len(&self) -> f32 {
        (self.p1[0] - self.p0[0]).hypot(self.p1[1] - self.p0[1])
    }
    /// Exact signed bend in px from 48-byte `motion.x` (no 8-bit quantization!).
    fn bend_px(&self) -> f32 {
        self.bend_px_val
    }
    /// Unit direction and its `perp = (-dir.y, dir.x)` (the shader's frame).
    fn frame(&self) -> ([f32; 2], [f32; 2]) {
        let l = self.seg_len();
        let d = [(self.p1[0] - self.p0[0]) / l, (self.p1[1] - self.p0[1]) / l];
        (d, [-d[1], d[0]])
    }
}

/// The one stroke at t=0, with its rendered (depth-shrunk) radius.
fn stroke(eng: &mut BrushworkEngine) -> Stroke {
    eng.step(0.0, 1.0 / 60.0, 960.0, 720.0, None, Some(0.0), false);
    let c = &eng.instance_bytes()[..BRUSHWORK_INSTANCE_STRIDE_BYTES];
    let f = |o: usize| f32::from_le_bytes(c[o..o + 4].try_into().unwrap());
    let p = eng.params_f32();
    let (smaller, dark_from, dark_over) = (p[4], p[5], p[6]);
    let depth_t = ((f(20) - dark_from) / dark_over.max(0.05)).clamp(0.0, 1.0);
    let radius = (f(16) * (1.0 - smaller * 0.22 * depth_t)).max(1.0);
    Stroke {
        p0: [f(0), f(4)],
        p1: [f(8), f(12)],
        radius,
        bend_px_val: f(32),
        rest_angle: c[29],
    }
}

/// The contract's signed bend in px for `y = x²` at the head, `sign` +1 flowing right.
fn expected_bend_px(s: &Stroke, sign: f32) -> f32 {
    let lx = (s.p1[0] - CX) / UNIT;
    let kappa = sign * (2.0 / UNIT) / (1.0 + 4.0 * lx * lx).powf(1.5);
    (0.5 * kappa * s.seg_len().powi(2)).clamp(-s.radius, s.radius)
}

#[test]
fn curved_guide_bends_toward_its_inside_and_flips_on_reverse() {
    let right = stroke(&mut engine(Some(parabola(0.1)), 28.0, 0.0));
    let left = stroke(&mut engine(Some(parabola(-0.1)), 28.0, 0.0));
    for (s, sign) in [(&right, 1.0), (&left, -1.0)] {
        assert!(s.seg_len() >= 0.35, "a guided dab moves: {}", s.seg_len());
        let want = expected_bend_px(s, sign);
        assert!((s.bend_px() - want).abs() <= 0.25, "bend {} vs {want}", s.bend_px());
    }
    assert!(right.bend_px() > 1.0 && left.bend_px() < -1.0, "{} / {}", right.bend_px(), left.bend_px());
    assert!((right.bend_px() + left.bend_px()).abs() <= 0.2, "mirror");
}

#[test]
fn longer_dabs_bend_more() {
    let short = stroke(&mut engine(Some(parabola(0.1)), 6.0, 0.0));
    let long = stroke(&mut engine(Some(parabola(0.1)), 28.0, 0.0));
    assert!(long.seg_len() > short.seg_len());
    assert!(long.bend_px() > short.bend_px() && short.bend_px() >= 0.0, "{} vs {}", long.bend_px(), short.bend_px());
    assert!((short.bend_px() - expected_bend_px(&short, 1.0)).abs() <= 0.25);
}

#[test]
fn straight_guide_is_neutral_and_resting_dabs_keep_painted_angles() {
    for speed in [0.1, -0.1] {
        let s = stroke(&mut engine(Some(straight(speed)), 28.0, 45.0));
        assert!(s.seg_len() >= 0.35);
        assert!(s.bend_px().abs() < 1e-4, "a straight guide does not bend: {}", s.bend_px());
        // With 48-byte layout, `brush.y` ALWAYS preserves painted 45° (byte 64) even while moving!
        assert_eq!(s.rest_angle, 64);
    }
    // no guide: a resting dab keeps its painted 45° (byte 64)
    let rest = stroke(&mut engine(None, 28.0, 45.0));
    assert!(rest.seg_len() < 0.35);
    assert_eq!(rest.rest_angle, 64);
}

#[test]
fn selection_follows_the_bent_tail() {
    let mut eng = engine(Some(parabola(0.1)), 28.0, 0.0);
    let s = stroke(&mut eng);
    let bend = s.bend_px();
    assert!(bend > 3.0, "needs a visible bend: {bend}");
    let (d, n) = s.frame();
    // the tail's centre: back half a segment from the middle, then the bend along perp
    let mid = [(s.p0[0] + s.p1[0]) * 0.5, (s.p0[1] + s.p1[1]) * 0.5];
    let h = s.seg_len() * 0.5;
    let at = |off: f32| [mid[0] - d[0] * h + n[0] * off, mid[1] - d[1] * h + n[1] * off];

    // just inside the bent rim: a straight capsule would miss it
    let inside = at(bend + s.radius - 1.0);
    assert!(bend - 1.0 > 0.0, "a straight stroke would be outside here");
    assert_eq!(eng.pick_entity(inside[0], inside[1], 0.0), Some(0), "bent tail is picked");
    // just outside the bent rim on the other side: a straight capsule would still cover it
    let outside = at(bend - s.radius - 1.0);
    assert!(s.radius - bend + 1.0 < s.radius, "a straight stroke would cover this");
    assert_eq!(eng.pick_entity(outside[0], outside[1], 0.0), None, "the vacated side misses");
}
