//! Transition curves from DotworkEval/StateMachine.swift (`StateMachine.Curve`), bit for bit,
//! and Dotwork's natural springs with velocity carry for interrupted transitions.
//!
//! A curve maps 0-1 time to 0-1 progress (springs overshoot in between): `linear`, `easeIn`,
//! `easeOut`, `easeInOut` (the CSS curves), `cubic(x1, y1, x2, y2)` (CSS cubic-bezier) and `spring` /
//! `spring(bounce)` with bounce 0 (none) to 0.9, settling by the transition's end.
//!
//! [`Progress`] runs the same curves with an initial velocity. Starting at rest it is exactly the
//! curve; starting in motion (a transition interrupted mid-flight and sent somewhere new) a spring
//! keeps the motion's velocity and settles a little later, which [`Progress::settle`] reports.

use crate::eval::num::{clamp01, swift_double, swift_max, swift_min};

/// A transition's `curve`.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub enum Curve {
    #[default]
    Linear,
    Cubic(f64, f64, f64, f64),
    Spring { bounce: f64 },
}

impl Curve {
    /// `Curve(text)`: the curve a name means; anything unknown (or missing) is linear.
    pub fn new(text: Option<&str>) -> Self {
        Self::parse(text.unwrap_or("")).unwrap_or(Self::Linear)
    }

    /// The curve a name means, or `None` for a name this doesn't know. Empty means linear. Spaces
    /// (only U+0020) are ignored anywhere; names are case-sensitive.
    pub fn parse(text: &str) -> Option<Self> {
        let text: String = text.chars().filter(|c| *c != ' ').collect();
        match text.as_str() {
            "" | "linear" => Some(Self::Linear),
            "easeIn" => Some(Self::Cubic(0.42, 0.0, 1.0, 1.0)),
            "easeOut" => Some(Self::Cubic(0.0, 0.0, 0.58, 1.0)),
            "easeInOut" => Some(Self::Cubic(0.42, 0.0, 0.58, 1.0)),
            "spring" => Some(Self::Spring { bounce: 0.0 }),
            _ => {
                let args = arguments(&text);
                if !args.iter().all(|v| v.is_finite()) {
                    return None;
                }
                if text.starts_with("cubic(") && args.len() == 4 {
                    return Some(Self::Cubic(clamp01(args[0]), args[1], clamp01(args[2]), args[3]));
                }
                if text.starts_with("spring(") && args.len() == 1 {
                    return Some(Self::Spring { bounce: swift_min(0.9, swift_max(0.0, args[0])) });
                }
                None
            }
        }
    }

    /// A transition curve as the Dotwork designers name them: the engine's names, plus the natural
    /// presets `smooth`, `snappy` and `bouncy` (any case) for springs.
    pub fn parse_transition(text: &str) -> Option<Self> {
        match text.trim().to_ascii_lowercase().as_str() {
            "smooth" => Some(SpringPreset::Smooth.curve()),
            "snappy" => Some(SpringPreset::Snappy.curve()),
            "bouncy" => Some(SpringPreset::Bouncy.curve()),
            _ => Self::parse(text),
        }
    }

    /// The curve written so [`Curve::parse`] reads it back exactly.
    pub fn to_text(self) -> String {
        match self {
            Self::Linear => "linear".to_owned(),
            Self::Cubic(a, b, c, d) => format!("cubic({a},{b},{c},{d})"),
            Self::Spring { bounce } => format!("spring({bounce})"),
        }
    }

    /// Progress at 0-1 time `t`: 0 at or before 0, 1 at or after 1.
    pub fn eval(self, t: f64) -> f64 {
        if !t.is_finite() || t <= 0.0 {
            return 0.0;
        }
        if t >= 1.0 {
            return 1.0;
        }
        match self {
            Self::Linear => t,
            Self::Cubic(x1, y1, x2, y2) => bezier(t, x1, y1, x2, y2),
            Self::Spring { bounce } => {
                // A damped spring tuned to settle within 1% by t = 1.
                let zeta = 1.0 - bounce;
                if zeta >= 1.0 {
                    let w = 6.6;
                    return 1.0 - (1.0 + w * t) * (-w * t).exp();
                }
                let w = 4.6 / zeta;
                let wd = w * (1.0 - zeta * zeta).sqrt();
                1.0 - (-zeta * w * t).exp() * ((wd * t).cos() + zeta * w / wd * (wd * t).sin())
            }
        }
    }

    /// Whether the curve is a spring (springs carry velocity into an interruption; geometric
    /// curves restart from rest).
    pub fn is_spring(self) -> bool {
        matches!(self, Self::Spring { .. })
    }
}

/// `Curve.arguments`: the numbers between `(` and a final `)`, split on commas keeping empty parts;
/// any part that isn't a number empties the list.
fn arguments(text: &str) -> Vec<f64> {
    let Some(open) = text.find('(') else {
        return Vec::new();
    };
    if !text.ends_with(')') || open + 1 > text.len() - 1 {
        return Vec::new();
    }
    let inner = &text[open + 1..text.len() - 1];
    let mut out = Vec::new();
    for part in inner.split(',') {
        match swift_double(part) {
            Some(v) => out.push(v),
            None => return Vec::new(),
        }
    }
    out
}

#[inline]
fn coordinate(s: f64, p1: f64, p2: f64) -> f64 {
    let c = 3.0 * p1;
    let b = 3.0 * (p2 - p1) - c;
    let a = 1.0 - c - b;
    ((a * s + b) * s + c) * s
}

#[inline]
fn slope(s: f64, p1: f64, p2: f64) -> f64 {
    let c = 3.0 * p1;
    let b = 3.0 * (p2 - p1) - c;
    let a = 1.0 - c - b;
    (3.0 * a * s + 2.0 * b) * s + c
}

/// The bezier parameter `s` whose x is `x`: 8 Newton steps, then 60 of bisection.
fn bezier_parameter(x: f64, x1: f64, x2: f64) -> f64 {
    let mut s = x;
    for _ in 0..8 {
        let error = coordinate(s, x1, x2) - x;
        if error.abs() < 1e-7 {
            return s;
        }
        let d = slope(s, x1, x2);
        if d.abs() < 1e-6 {
            break;
        }
        s -= error / d;
    }
    let (mut lo, mut hi) = (0.0, 1.0);
    s = x;
    for _ in 0..60 {
        let value = coordinate(s, x1, x2);
        if (value - x).abs() < 1e-7 {
            break;
        }
        if value < x {
            lo = s;
        } else {
            hi = s;
        }
        s = (lo + hi) / 2.0;
    }
    s
}

/// y at x on the CSS cubic-bezier through (0,0), (x1,y1), (x2,y2), (1,1).
pub fn bezier(x: f64, x1: f64, y1: f64, x2: f64, y2: f64) -> f64 {
    coordinate(bezier_parameter(x, x1, x2), y1, y2)
}

/// dy/dx at x on the same bezier.
pub fn bezier_slope(x: f64, x1: f64, y1: f64, x2: f64, y2: f64) -> f64 {
    let s = bezier_parameter(x, x1, x2);
    let dx = slope(s, x1, x2);
    if dx.abs() < 1e-12 {
        return 0.0;
    }
    slope(s, y1, y2) / dx
}

// MARK: - Natural springs

/// Dotwork's named natural transitions (Apple's perceptual duration + bounce).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SpringPreset {
    /// Critically damped: a calm settle with no overshoot. The default for render modules.
    Smooth,
    /// A tight spring with a little energy, for toggles.
    Snappy,
    /// An underdamped spring with a playful settle.
    Bouncy,
}

impl SpringPreset {
    pub fn bounce(self) -> f64 {
        match self {
            Self::Smooth => 0.0,
            Self::Snappy => 0.15,
            Self::Bouncy => 0.3,
        }
    }

    /// The perceptual duration a designer starts from, in seconds.
    pub fn default_duration_secs(self) -> f64 {
        match self {
            Self::Smooth => 0.55,
            Self::Snappy => 0.35,
            Self::Bouncy => 0.55,
        }
    }

    pub fn curve(self) -> Curve {
        Curve::Spring { bounce: self.bounce() }
    }
}

/// The default transition between scenes: `Smooth`, 0.55 s.
pub const DEFAULT_TRANSITION_SECS: f64 = 0.55;

/// A curve run from an initial velocity, in normalized time (the transition's duration is 1).
///
/// `v0` is d(progress)/d(normalized time) at the start. With `v0 == 0` every method is exactly the
/// curve. Springs solve the damped oscillator analytically from position 0 and velocity `v0`, so an
/// interrupted transition keeps both its position and its velocity; geometric curves ignore `v0`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Progress {
    pub curve: Curve,
    pub v0: f64,
}

impl Progress {
    pub fn new(curve: Curve, v0: f64) -> Self {
        let v0 = if v0.is_finite() && curve.is_spring() { v0 } else { 0.0 };
        Self { curve, v0 }
    }

    pub fn at_rest(curve: Curve) -> Self {
        Self { curve, v0: 0.0 }
    }

    /// Progress at normalized time `t`: 0 at or before 0, exactly 1 from [`Progress::settle`] on.
    pub fn at(&self, t: f64) -> f64 {
        match self.spring() {
            Some(spring) if self.v0 != 0.0 => {
                if t <= 0.0 {
                    return 0.0;
                }
                if t >= spring.settle_time(self.v0) {
                    return 1.0;
                }
                1.0 - spring.error(t, self.v0)
            }
            _ => self.curve.eval(t),
        }
    }

    /// d(progress)/d(normalized time) at `t`.
    pub fn velocity(&self, t: f64) -> f64 {
        if t < 0.0 {
            return 0.0;
        }
        match self.curve {
            Curve::Linear => {
                if t < 1.0 {
                    1.0
                } else {
                    0.0
                }
            }
            Curve::Cubic(x1, y1, x2, y2) => {
                if t >= 1.0 {
                    0.0
                } else {
                    bezier_slope(t, x1, y1, x2, y2)
                }
            }
            Curve::Spring { bounce } => {
                let spring = NaturalSpring { bounce };
                if t >= spring.settle_time(self.v0) {
                    return 0.0;
                }
                -spring.error_velocity(t, self.v0)
            }
        }
    }

    /// Normalized time from which progress is exactly 1: 1 for every curve at rest, later for a
    /// spring started with enough velocity that it hasn't settled by 1.
    pub fn settle(&self) -> f64 {
        match self.spring() {
            Some(spring) => spring.settle_time(self.v0),
            None => 1.0,
        }
    }

    fn spring(&self) -> Option<NaturalSpring> {
        match self.curve {
            Curve::Spring { bounce } => Some(NaturalSpring { bounce }),
            _ => None,
        }
    }
}

/// The engine's spring (`spring(bounce)`), solved from any initial velocity. Normalized time; the
/// error `e = 1 - progress` starts at 1 with `e'(0) = -v0`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NaturalSpring {
    pub bounce: f64,
}

impl NaturalSpring {
    pub fn new(bounce: f64) -> Self {
        Self { bounce: swift_min(0.9, swift_max(0.0, bounce)) }
    }

    /// (zeta, omega, damped omega); damped omega is 0 when critically damped.
    fn parameters(self) -> (f64, f64, f64) {
        let zeta = 1.0 - self.bounce;
        if zeta >= 1.0 {
            return (1.0, 6.6, 0.0);
        }
        let w = 4.6 / zeta;
        (zeta, w, w * (1.0 - zeta * zeta).sqrt())
    }

    /// The error coefficient of the sine (underdamped) or of `t` (critical).
    fn coefficient(self, v0: f64) -> f64 {
        let (zeta, w, wd) = self.parameters();
        if wd == 0.0 {
            w - v0
        } else {
            (zeta * w - v0) / wd
        }
    }

    /// `1 - progress` at `t > 0`.
    pub fn error(self, t: f64, v0: f64) -> f64 {
        if v0 == 0.0 {
            return 1.0 - (Curve::Spring { bounce: self.bounce }).eval(t);
        }
        let (zeta, w, wd) = self.parameters();
        let b = self.coefficient(v0);
        if wd == 0.0 {
            (1.0 + b * t) * (-w * t).exp()
        } else {
            (-zeta * w * t).exp() * ((wd * t).cos() + b * (wd * t).sin())
        }
    }

    /// d(error)/dt.
    pub fn error_velocity(self, t: f64, v0: f64) -> f64 {
        let (zeta, w, wd) = self.parameters();
        let b = self.coefficient(v0);
        if wd == 0.0 {
            (b - w * (1.0 + b * t)) * (-w * t).exp()
        } else {
            let decay = (-zeta * w * t).exp();
            let (sin, cos) = (wd * t).sin_cos();
            decay * ((-zeta * w + wd * b) * cos + (-zeta * w * b - wd) * sin)
        }
    }

    /// The error's envelope at `t`.
    fn envelope(self, t: f64, v0: f64) -> f64 {
        let (zeta, w, wd) = self.parameters();
        let b = self.coefficient(v0);
        if wd == 0.0 {
            (1.0 + b.abs() * t) * (-w * t).exp()
        } else {
            (1.0 + b * b).sqrt() * (-zeta * w * t).exp()
        }
    }

    /// When to call it settled: the first time from 1 on that the envelope is no larger than the
    /// at-rest spring's envelope at 1 (where the engine's curve snaps to 1). Exactly 1 at rest.
    pub fn settle_time(self, v0: f64) -> f64 {
        if v0 == 0.0 || !v0.is_finite() {
            return 1.0;
        }
        let threshold = self.envelope(1.0, 0.0);
        if self.envelope(1.0, v0) <= threshold {
            return 1.0;
        }
        let (zeta, w, wd) = self.parameters();
        if wd != 0.0 {
            let ratio = self.envelope(0.0, v0) / self.envelope(0.0, 0.0);
            return swift_max(1.0, 1.0 + ratio.ln() / (zeta * w));
        }
        // Critically damped: the envelope falls monotonically past 1; bracket, then bisect.
        let mut hi = 2.0;
        while self.envelope(hi, v0) > threshold && hi < 1e6 {
            hi *= 2.0;
        }
        let mut lo = 1.0;
        for _ in 0..80 {
            let mid = 0.5 * (lo + hi);
            if self.envelope(mid, v0) > threshold {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        hi
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names() {
        assert_eq!(Curve::parse("spring"), Some(Curve::Spring { bounce: 0.0 }));
        assert_eq!(Curve::parse(" ease In Out "), Some(Curve::Cubic(0.42, 0.0, 0.58, 1.0)));
        assert_eq!(Curve::parse("spring(2)"), Some(Curve::Spring { bounce: 0.9 }));
        assert_eq!(Curve::parse("spring(-1)"), Some(Curve::Spring { bounce: 0.0 }));
        assert_eq!(Curve::parse("cubic(2, 0, -1, 1)"), Some(Curve::Cubic(1.0, 0.0, 0.0, 1.0)));
        for unknown in ["SPRING", "spring()", "cubic(1, 2)", "cubic(0.1,0.2,0.3,)", "ease in", "nonsense", "cubic(a,b,c,d)"] {
            assert_eq!(Curve::parse(unknown), None, "{unknown}");
        }
        assert_eq!(Curve::new(Some("nonsense")), Curve::Linear);
        assert_eq!(Curve::parse_transition("Smooth"), Some(Curve::Spring { bounce: 0.0 }));
    }

    #[test]
    fn text_round_trips() {
        for c in [Curve::Linear, Curve::Cubic(0.25, 0.1, 0.25, 1.0), Curve::Spring { bounce: 0.3 }, Curve::Spring { bounce: 0.1 }] {
            assert_eq!(Curve::parse(&c.to_text()), Some(c));
        }
    }

    #[test]
    fn progress_at_rest_is_the_curve() {
        for curve in [Curve::Linear, Curve::Cubic(0.42, 0.0, 0.58, 1.0), Curve::Spring { bounce: 0.0 }, Curve::Spring { bounce: 0.4 }] {
            let p = Progress::at_rest(curve);
            for i in -2..=24 {
                let t = f64::from(i) / 20.0;
                assert_eq!(p.at(t).to_bits(), curve.eval(t).to_bits());
            }
            assert_eq!(p.settle(), 1.0);
        }
    }

    #[test]
    fn spring_velocity_matches_finite_differences() {
        for bounce in [0.0, 0.3, 0.8] {
            for v0 in [-3.0, 0.0, 2.5, 9.0] {
                let p = Progress::new(Curve::Spring { bounce }, v0);
                let h = 1e-6;
                // The start velocity is v0.
                let start = (p.at(h) - 0.0) / h;
                assert!((start - v0).abs() < 1e-3 * (1.0 + v0.abs()), "bounce {bounce} v0 {v0}: {start}");
                for t in [0.1, 0.3, 0.6, 0.9] {
                    let numeric = (p.at(t + h) - p.at(t - h)) / (2.0 * h);
                    let analytic = p.velocity(t);
                    assert!((numeric - analytic).abs() < 1e-4 * (1.0 + analytic.abs()), "bounce {bounce} v0 {v0} t {t}");
                }
            }
        }
    }

    #[test]
    fn moving_springs_settle_later_but_close() {
        for bounce in [0.0, 0.3] {
            let p = Progress::new(Curve::Spring { bounce }, 8.0);
            let settle = p.settle();
            assert!(settle >= 1.0);
            // The snap at settle is no bigger than the at-rest spring's envelope at 1, where the
            // engine's own curve snaps.
            let jump = (1.0 - p.at(settle - 1e-9)).abs();
            let limit = NaturalSpring { bounce }.envelope(1.0, 0.0);
            assert!(jump <= limit + 1e-6, "{jump} vs {limit}");
        }
    }

    #[test]
    fn bezier_slope_matches_finite_differences() {
        let (x1, y1, x2, y2) = (0.42, 0.0, 0.58, 1.0);
        for x in [0.1, 0.3, 0.5, 0.7, 0.9] {
            let h = 1e-6;
            let numeric = (bezier(x + h, x1, y1, x2, y2) - bezier(x - h, x1, y1, x2, y2)) / (2.0 * h);
            assert!((numeric - bezier_slope(x, x1, y1, x2, y2)).abs() < 1e-3);
        }
    }
}
