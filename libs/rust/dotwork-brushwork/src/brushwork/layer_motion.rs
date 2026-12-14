//! Native multiplane layer motion: the per-layer visibility/opacity, light `pulse`, cosine
//! `parallax` clock, wrapping `drift` and bottom-anchored wind `sway` of a web `Backplate`
//! (`libs/particle-shapes/src/backplates.js`), re-expressed for Rust/Metal brushstrokes.
//!
//! The web pass warps texture lookups (`sample = uv - d(uv)`); strokes are moved forward instead
//! (`stroke = rest + d(rest)`), which is the same picture to first order. [`LayerMotion::at`] does
//! every per-frame trig once per layer; [`LayerFrame::transform`] is allocation-free per stroke.

use std::f64::consts::{PI, TAU};

use serde_json::Value;

/// One layer's motion, decoded once from its raw web `Backplate` JSON object.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct LayerMotion {
    visible: bool,
    opacity: f32,
    parallax: [f32; 2],
    parallax_duration: f32,
    drift: [f32; 2],
    /// `[amplitude, frequency, anchorY]`, anchor in texture rows (0 top, 1 bottom).
    sway: [f32; 3],
    /// `[min, max, periodSeconds]` opacity multiplier.
    pulse: Option<[f32; 3]>,
    wrap: bool,
}

/// One layer at one moment: everything the per-stroke [`LayerFrame::transform`] needs, precomputed.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct LayerFrame {
    /// Parallax offset in page-width units, y down. It is the same for every depth (no perspective
    /// factor), so an attached light sharing its parent's `parallax` stays locked to it.
    pub(super) offset: [f32; 2],
    /// Final opacity (visibility, base opacity and pulse); 0 when the web pass would skip it.
    pub(super) opacity: f32,
    /// Drift shift in texture units (+x right, +y down) and whether x wraps.
    shift: [f32; 2],
    wrap: bool,
    sway_amp: f32,
    anchor: f32,
    /// Sway clock phases (radians, reduced): primary, rustle, lift.
    phase: [f32; 3],
}

impl LayerMotion {
    /// Decodes with the web pass's lenient defaults (`createBackplatePass().set`).
    pub(super) fn decode(bp: &Value) -> Self {
        let num = |v: Option<&Value>| {
            v.and_then(Value::as_f64)
                .map(|v| v as f32)
                .filter(|v| v.is_finite())
        };
        let list = |key: &str, min: usize| {
            bp.get(key)
                .and_then(Value::as_array)
                .filter(|a| a.len() >= min)
                .map(Vec::as_slice)
        };
        // JS `Number(v) || fallback`: missing, non-numeric and zero all fall back.
        let at = |a: &[Value], i: usize, fb: f32| num(a.get(i)).filter(|v| *v != 0.0).unwrap_or(fb);
        let pair = |key: &str| list(key, 2).map_or([0.0; 2], |a| [at(a, 0, 0.0), at(a, 1, 0.0)]);
        Self {
            visible: !matches!(bp.get("visible"), Some(Value::Bool(false))),
            opacity: num(bp.get("opacity")).unwrap_or(1.0),
            parallax: pair("parallax"),
            parallax_duration: num(bp.get("parallaxDuration"))
                .filter(|d| *d > 0.0)
                .unwrap_or(15.0),
            drift: pair("drift"),
            sway: list("sway", 3).map_or([0.0, 0.0, 1.0], |a| {
                [at(a, 0, 0.0), at(a, 1, 1.4), at(a, 2, 0.9)]
            }),
            pulse: list("pulse", 3).map(|a| [at(a, 0, 0.0), at(a, 1, 1.0), at(a, 2, 6.0).max(0.2)]),
            wrap: truthy(bp.get("wrap")),
        }
    }

    /// The layer at `seconds` on the shared scene clock.
    pub(super) fn at(&self, seconds: f32) -> LayerFrame {
        let t = f64::from(seconds);
        let mut opacity = if self.visible { self.opacity } else { 0.0 };
        if let Some([lo, hi, period]) = self.pulse {
            let wave = ((TAU * t / f64::from(period)) % TAU).sin() as f32;
            let shaped = (wave * 1.45 + 0.5).clamp(0.0, 1.0);
            opacity *= lo + (hi - lo) * shaped * shaped * (3.0 - 2.0 * shaped);
        }
        if opacity <= 0.004 {
            opacity = 0.0;
        }
        let share = (-((PI * t / f64::from(self.parallax_duration)) % TAU).cos() * 0.5) as f32;
        let freq = f64::from(self.sway[1].max(0.1));
        let phase = |k: f64| ((t * freq * k) % TAU) as f32;
        let shift = |d: f32| ((f64::from(d) * t) % 1.0) as f32;
        LayerFrame {
            offset: [self.parallax[0] * share, self.parallax[1] * share],
            opacity,
            shift: [shift(self.drift[0]), shift(self.drift[1])],
            wrap: self.wrap,
            sway_amp: self.sway[0],
            anchor: self.sway[2].max(0.05),
            phase: [phase(1.0), phase(1.9), phase(0.85)],
        }
    }
}

impl LayerFrame {
    /// Moves one rest stroke point in layer-local coordinates (`x` in `-0.5..0.5` of the layer
    /// width, `y` down in `-aspect/2..aspect/2`, `aspect = height / width`) to where the web pass
    /// shows it. The parallax `offset` is not included; apply it separately in page-width units.
    pub(super) fn transform(&self, x: f32, y: f32, aspect: f32) -> [f32; 2] {
        let aspect = aspect.max(1e-4);
        let v = y / aspect + 0.5;
        // Drift: content slides by `shift`; only x repeats (web `TEXTURE_WRAP_S`, T clamps).
        let mut qx = x + 0.5 + self.shift[0];
        if self.wrap {
            qx -= qx.floor();
        }
        let mut qy = v + self.shift[1];
        if self.sway_amp > 0.0001 {
            // Sway is evaluated at the lookup coordinate (unwrapped drifted u, rest v).
            let u = qx - self.shift[0];
            let rise = ((self.anchor - v) / self.anchor).clamp(0.0, 1.0);
            let bend = rise.powf(1.65) * self.sway_amp;
            if bend > 0.0 {
                let primary = (self.phase[0] + v * 2.2).sin();
                let rustle = (self.phase[1] + u * 5.2 + v * 3.6).sin();
                qx += bend * (primary * 0.68 + rustle * 0.32);
                qy += bend * 0.18 * (self.phase[2] + u * 2.5).cos();
            }
        }
        [qx - 0.5, (qy - 0.5) * aspect]
    }
}

/// JS `Boolean(v)` for a JSON value.
fn truthy(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64().is_some_and(|f| f != 0.0),
        Some(Value::String(s)) => !s.is_empty(),
        Some(_) => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn close(a: [f32; 2], b: [f32; 2]) -> bool {
        (a[0] - b[0]).abs() < 1e-5 && (a[1] - b[1]).abs() < 1e-5
    }

    #[test]
    fn zero_motion_is_identity_and_fully_opaque() {
        let m = LayerMotion::decode(&json!({ "id": "sky" }));
        for s in [0.0, 1.7, 42.0, 3600.0] {
            let f = m.at(s);
            assert_eq!(f.offset, [0.0, 0.0]);
            assert_eq!(f.opacity, 1.0);
            for (x, y) in [(-0.5, -0.375), (0.0, 0.0), (0.49, 0.37)] {
                assert!(close(f.transform(x, y, 0.75), [x, y]));
            }
        }
        let hidden = LayerMotion::decode(&json!({ "visible": false, "opacity": 0.8 }));
        assert_eq!(hidden.at(1.0).opacity, 0.0);
        assert_eq!(LayerMotion::decode(&json!({ "opacity": 0.5 })).at(3.0).opacity, 0.5);
    }

    #[test]
    fn sway_keeps_ground_planted_and_bends_the_canopy() {
        let aspect = 0.75;
        let m = LayerMotion::decode(&json!({ "sway": [0.03, 1.6, 0.9] }));
        let (mut top_moved, mut lower_max, mut upper_max) = (false, 0.0_f32, 0.0_f32);
        for i in 0..200 {
            let f = m.at(i as f32 * 0.137);
            // At and below the anchor row (v >= 0.9), roots never move.
            for v in [0.9_f32, 0.95, 1.0] {
                let y = (v - 0.5) * aspect;
                assert!(close(f.transform(0.1, y, aspect), [0.1, y]));
            }
            let top = f.transform(0.1, -0.5 * aspect, aspect);
            top_moved |= (top[0] - 0.1).abs() > 0.005;
            assert!((top[0] - 0.1).abs() <= 0.03 + 1e-6);
            lower_max = lower_max.max((f.transform(0.1, 0.3 * aspect, aspect)[0] - 0.1).abs());
            upper_max = upper_max.max((f.transform(0.1, -0.3 * aspect, aspect)[0] - 0.1).abs());
        }
        assert!(top_moved, "canopy should sway");
        assert!(upper_max > lower_max, "bend rises away from the ground");
    }

    #[test]
    fn coupled_parallax_is_depth_independent_cosine() {
        let parent = LayerMotion::decode(&json!({
            "depth": 0.48, "parallax": [0.021, 0.0042], "parallaxDuration": 10.0
        }));
        let light = LayerMotion::decode(&json!({
            "depth": 0.475, "parallax": [0.021, 0.0042], "parallaxDuration": 10.0,
            "pulse": [0, 1, 6.2]
        }));
        for i in 0..50 {
            let s = i as f32 * 0.61;
            assert_eq!(parent.at(s).offset, light.at(s).offset);
        }
        assert!(close(parent.at(0.0).offset, [-0.0105, -0.0021]));
        assert!(close(parent.at(5.0).offset, [0.0, 0.0]));
        assert!(close(parent.at(10.0).offset, [0.0105, 0.0021]));
        // Default duration is 15 s.
        let default = LayerMotion::decode(&json!({ "parallax": [0.02, 0.0] }));
        assert!(close(default.at(15.0).offset, [0.01, 0.0]));
    }

    #[test]
    fn pulse_dwells_on_and_off_smoothly() {
        let m = LayerMotion::decode(&json!({ "opacity": 0.8, "pulse": [0.0, 1.0, 8.0] }));
        assert!((m.at(2.0).opacity - 0.8).abs() < 1e-5, "peak is fully on");
        assert_eq!(m.at(6.0).opacity, 0.0, "trough is fully off (skipped)");
        assert!((m.at(0.0).opacity - 0.4).abs() < 1e-5, "midpoint is half");
        // Dwell: well before the peak it is already fully on.
        assert!((m.at(1.5).opacity - 0.8).abs() < 1e-5);
        let floor = LayerMotion::decode(&json!({ "pulse": [0.3, 0.9, 0.0] }));
        assert_eq!(floor.pulse, Some([0.3, 0.9, 6.0]));
        assert!((floor.at(4.5).opacity - 0.3).abs() < 1e-5);
    }

    #[test]
    fn drift_wraps_horizontally_and_slides_unwrapped_otherwise() {
        let m = LayerMotion::decode(&json!({ "drift": [0.1, 0.0], "wrap": true }));
        let f = m.at(4.0); // shift 0.4 of the width
        assert!(close(f.transform(-0.2, 0.1, 0.75), [0.2, 0.1]));
        assert!(close(f.transform(0.3, 0.1, 0.75), [-0.3, 0.1]), "wraps past the right edge");
        for i in 0..100 {
            let p = m.at(i as f32 * 0.9).transform(0.45, 0.0, 0.75);
            assert!((-0.5..0.5).contains(&p[0]));
        }
        let home = m.at(10.0).transform(0.1, 0.0, 0.75);
        assert!(close(home, [0.1, 0.0]), "a full cycle returns home");
        let clamp = LayerMotion::decode(&json!({ "drift": [0.1, 0.05] }));
        assert!(close(clamp.at(4.0).transform(0.3, 0.0, 0.75), [0.7, 0.2 * 0.75]));
    }
}
