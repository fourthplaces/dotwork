//! Closed-form analytic velocity-preserving damped harmonic oscillator (`PhysicalSpring`).
//!
//! 100% pure and O(1) at arbitrary timestamps `t >= 0` (no fixed-timestep integration drift),
//! matching Apple WWDC 2023 perceptual `(duration, bounce)` parameterization while carrying
//! live `(value, velocity)` across mid-flight interruptions.
//!
//! The math is one kernel, [`Oscillator`] (docs/skin-dsl-and-springs.md, section 5.2): the
//! closed forms in each [`Damping`] regime, the rest predicate (`|d| <= 1e-4 span` and
//! `|v| <= 1e-3 span / T`, or `e^(-zeta omega0 t) < 1e-5` in every regime) and the [`SpringLane`]
//! whose `settle` is the time from which it holds for good. [`PhysicalSpring`] here and
//! `dotwork_eval::PhysicalSpring` both evaluate through it, so every frontend moves a spring the
//! same way: a single [`PhysicalSpring::evaluate`] samples the closed form and the predicate at its
//! time, and the evaluator's compiled lanes cache each lane's `settle`.

use std::f64::consts::PI;

/// The largest bounce a physical spring takes (section 5.2: `b` in `(-1, 0.95]`).
pub const MAX_BOUNCE: f64 = 0.95;
/// At rest once `e^(-zeta omega0 t)` is below this (section 5.2, step 4)...
pub const REST_DECAY: f64 = 1e-5;
/// ...or once the displacement is within this fraction of the span...
pub const REST_DISPLACEMENT: f64 = 1e-4;
/// ...and the velocity within this fraction of `span / duration`.
pub const REST_VELOCITY: f64 = 1e-3;
/// The smallest span the rest predicate measures against.
pub const MIN_SPAN: f64 = 1e-6;

/// The span a value's rest predicate measures against (section 5.2, step 4): `max(1e-6, max - min)`
/// for a number with both bounds, else 1 (colour channels, unbounded numbers).
pub fn rest_span(min: Option<f64>, max: Option<f64>) -> f64 {
    match (min, max) {
        (Some(lo), Some(hi)) if lo.is_finite() && hi.is_finite() => (hi - lo).max(MIN_SPAN),
        _ => 1.0,
    }
}

/// How a spring returns to its target.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Damping {
    /// `zeta < 1`: overshoots and rings (`bounce > 0`).
    Under,
    /// `zeta == 1`: the fastest return with no overshoot (`bounce == 0`).
    Critical,
    /// `zeta > 1`: slow and viscous (`bounce < 0`).
    Over,
}

/// One scalar's spring from the moment it started: displacement from the target and velocity then,
/// the span its rest predicate measures against, and `settle`, the time from which it is at rest
/// for good (seconds after the start).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SpringLane {
    pub d0: f64,
    pub v0: f64,
    pub span: f64,
    pub settle: f64,
}

/// The shared spring kernel of section 5.2: a damped harmonic oscillator with natural frequency
/// `omega0` and damping ratio `zeta`, and the perceptual `duration` its rest predicate's velocity
/// bound is measured against.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Oscillator {
    pub duration: f64,
    pub omega0: f64,
    pub zeta: f64,
}

impl Oscillator {
    /// Apple's `Spring(duration:bounce:)`: `omega0 = 2 pi / T`, `zeta = 1 - b` for `b >= 0` and
    /// `1 / (1 + b)` for `b < 0`. No range check (see [`Oscillator::new`]).
    pub fn from_perceptual(duration: f64, bounce: f64) -> Self {
        let zeta = if bounce >= 0.0 { 1.0 - bounce } else { 1.0 / (1.0 + bounce) };
        Self { duration, omega0: 2.0 * PI / duration, zeta }
    }

    /// [`Oscillator::from_perceptual`], or `None` unless `duration` is finite and positive and
    /// `bounce` is in `(-1, 0.95]`.
    pub fn new(duration: f64, bounce: f64) -> Option<Self> {
        let valid = duration.is_finite()
            && duration > 0.0
            && bounce.is_finite()
            && bounce > -1.0
            && bounce <= MAX_BOUNCE;
        valid.then(|| Self::from_perceptual(duration, bounce))
    }

    pub fn damping(&self) -> Damping {
        if self.zeta < 1.0 {
            Damping::Under
        } else if self.zeta > 1.0 {
            Damping::Over
        } else {
            Damping::Critical
        }
    }

    /// Displacement and velocity `t` seconds after starting from `(d0, v0)`, by the exact closed
    /// forms of section 5.2, before the rest predicate (see [`Oscillator::lane_at`]).
    pub fn state(&self, d0: f64, v0: f64, t: f64) -> (f64, f64) {
        let w = self.omega0;
        match self.damping() {
            Damping::Critical => {
                let a = d0;
                let b = v0 + w * d0;
                let e = (-w * t).exp();
                ((a + b * t) * e, (b - w * (a + b * t)) * e)
            }
            Damping::Under => {
                let z = self.zeta;
                let wd = w * (1.0 - z * z).sqrt();
                let a = d0;
                let b = (v0 + z * w * d0) / wd;
                let e = (-z * w * t).exp();
                let (sin, cos) = (wd * t).sin_cos();
                (
                    e * (a * cos + b * sin),
                    e * ((b * wd - z * w * a) * cos - (a * wd + z * w * b) * sin),
                )
            }
            Damping::Over => {
                let gamma = w * (self.zeta * self.zeta - 1.0).sqrt();
                let r1 = -self.zeta * w + gamma;
                let r2 = -self.zeta * w - gamma;
                let c1 = (v0 - r2 * d0) / (r1 - r2);
                let c2 = d0 - c1;
                let (e1, e2) = ((r1 * t).exp(), (r2 * t).exp());
                (c1 * e1 + c2 * e2, c1 * r1 * e1 + c2 * r2 * e2)
            }
        }
    }

    /// The rest predicate of section 5.2, step 4, in every regime: `|d| <= 1e-4 span` and
    /// `|v| <= 1e-3 span / T`, or `e^(-zeta omega0 t) < 1e-5`. (Overdamped too: the decay is
    /// `zeta omega0`'s, not the slower root's.)
    pub fn at_rest(&self, d: f64, v: f64, t: f64, span: f64) -> bool {
        let near = d.abs() <= REST_DISPLACEMENT * span
            && v.abs() <= REST_VELOCITY * span / self.duration;
        near || (-self.zeta * self.omega0 * t).exp() < REST_DECAY
    }

    /// When `e^(-zeta omega0 t)` falls below `1e-5`: at rest from then on, whatever the state.
    pub fn decay_time(&self) -> f64 {
        (1.0 / REST_DECAY).ln() / (self.zeta * self.omega0)
    }

    /// A lane starting `(d0, v0)` from its target, measured against `span` (one that isn't finite
    /// measures against 1, any other against at least [`MIN_SPAN`]).
    ///
    /// Its `settle` is the earliest of the decay time and the time from which the envelopes of
    /// `|d|` and `|v|` stay within the predicate's bounds: from `settle` on, the predicate holds
    /// at every time. (It may hold earlier too; [`Oscillator::lane_at`] shows the target whenever
    /// it does.) A pure function of the spring and its start: every frame rate and every seek
    /// agree on it.
    pub fn lane(&self, d0: f64, v0: f64, span: f64) -> SpringLane {
        let span = rest_measure(span);
        let settle = if self.rests_from_start(d0, v0, span) {
            0.0
        } else {
            self.envelope_time(d0, v0, span).min(self.decay_time())
        };
        SpringLane { d0, v0, span, settle }
    }

    /// Whether a lane starting `(d0, v0)` is at rest from its start, and so for good: a start that
    /// isn't finite, or one the predicate already holds for (`span` from [`rest_measure`]).
    fn rests_from_start(&self, d0: f64, v0: f64, span: f64) -> bool {
        !d0.is_finite() || !v0.is_finite() || self.at_rest(d0, v0, 0.0, span)
    }

    /// The lane's displacement and velocity `t` seconds after it started: exactly `(0, 0)` wherever
    /// the rest predicate holds and from `settle` on (springs snap cleanly to exact targets).
    pub fn lane_at(&self, lane: &SpringLane, t: f64) -> (f64, f64) {
        let t = t.max(0.0);
        if t >= lane.settle {
            return (0.0, 0.0);
        }
        let (d, v) = if t == 0.0 { (lane.d0, lane.v0) } else { self.state(lane.d0, lane.v0, t) };
        if self.at_rest(d, v, t, lane.span) {
            (0.0, 0.0)
        } else {
            (d, v)
        }
    }

    /// The time from which non-increasing bounds on `|d|` and `|v|` stay within the predicate's.
    fn envelope_time(&self, d0: f64, v0: f64, span: f64) -> f64 {
        let eps_d = REST_DISPLACEMENT * span;
        let eps_v = REST_VELOCITY * span / self.duration;
        let cap = self.decay_time();
        let w = self.omega0;
        match self.damping() {
            Damping::Under => {
                let z = self.zeta;
                let wd = w * (1.0 - z * z).sqrt();
                let (a, b) = (d0, (v0 + z * w * d0) / wd);
                let (p, q) = (b * wd - z * w * a, a * wd + z * w * b);
                let fall = |c: f64, eps: f64| if c > eps { (c / eps).ln() / (z * w) } else { 0.0 };
                fall(a.hypot(b), eps_d).max(fall(p.hypot(q), eps_v))
            }
            Damping::Critical => {
                let (a, b) = (d0, v0 + w * d0);
                // |d| <= (|a| + |b| t) e^(-w t), |v| <= (|b - w a| + w |b| t) e^(-w t): each rises
                // to its peak at t = 1/w - c0/c1, then falls.
                let d = |t: f64| (a.abs() + b.abs() * t) * (-w * t).exp();
                let v = |t: f64| ((b - w * a).abs() + w * b.abs() * t) * (-w * t).exp();
                let peak =
                    |c0: f64, c1: f64| if c1 > 0.0 { (1.0 / w - c0 / c1).max(0.0) } else { 0.0 };
                let td = falls_within(&d, eps_d, peak(a.abs(), b.abs()), cap);
                td.max(falls_within(&v, eps_v, peak((b - w * a).abs(), w * b.abs()), cap))
            }
            Damping::Over => {
                let gamma = w * (self.zeta * self.zeta - 1.0).sqrt();
                let (r1, r2) = (-self.zeta * w + gamma, -self.zeta * w - gamma);
                let c1 = (v0 - r2 * d0) / (r1 - r2);
                let c2 = d0 - c1;
                let d = |t: f64| c1.abs() * (r1 * t).exp() + c2.abs() * (r2 * t).exp();
                let v =
                    |t: f64| (c1 * r1).abs() * (r1 * t).exp() + (c2 * r2).abs() * (r2 * t).exp();
                falls_within(&d, eps_d, 0.0, cap).max(falls_within(&v, eps_v, 0.0, cap))
            }
        }
    }
}

/// The span a lane's rest predicate measures against: at least [`MIN_SPAN`], or 1 for a span that
/// isn't finite.
fn rest_measure(span: f64) -> f64 {
    if span.is_finite() {
        span.max(MIN_SPAN)
    } else {
        1.0
    }
}

/// For `f` non-increasing from `from` on, the earliest time in `[from, cap]` from which `f <= eps`
/// (`from` when it already is, `cap` when it isn't by then). Bisection: deterministic.
fn falls_within(f: &dyn Fn(f64) -> f64, eps: f64, from: f64, cap: f64) -> f64 {
    if f(from) <= eps {
        return from;
    }
    if cap <= from || f(cap) > eps {
        return cap.max(from);
    }
    let (mut lo, mut hi) = (from, cap);
    for _ in 0..64 {
        let mid = 0.5 * (lo + hi);
        if f(mid) > eps {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    hi
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SpringState {
    pub value: f64,
    pub velocity: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SpringSample {
    pub value: f64,
    pub velocity: f64,
    pub settled: bool,
}

/// Analytic physical spring parameterized by perceptual `duration` (seconds) and `bounce` in `(-1, 0.95]`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PhysicalSpring {
    pub duration: f64,
    pub bounce: f64,
    pub target: f64,
    /// Initial displacement `x0 - target` (shortest-arc wrapped when `wrap` is set).
    pub d0: f64,
    /// Initial velocity at `t = 0`.
    pub v0: f64,
    /// Optional modular wrap period (e.g. `360.0` for degrees).
    pub wrap: Option<f64>,
    /// Scale of the dial range for settle thresholds.
    pub span: f64,
}

impl PhysicalSpring {
    /// Smooth critically-damped default (`bounce = 0.0`).
    pub fn smooth(from: SpringState, target: f64, duration: f64, span: f64) -> Self {
        Self::new(from, target, duration, 0.0, None, span)
    }

    pub fn new(
        from: SpringState,
        target: f64,
        duration: f64,
        bounce: f64,
        wrap: Option<f64>,
        span: f64,
    ) -> Self {
        let d0 = shortest_displacement(from.value, target, wrap);
        Self {
            duration: duration.max(1e-4),
            bounce: bounce.clamp(-0.95, 0.95),
            target,
            d0,
            v0: from.velocity,
            wrap,
            span: span.abs().max(1e-6),
        }
    }

    /// The shared kernel this spring evaluates through.
    pub fn kernel(&self) -> Oscillator {
        Oscillator::from_perceptual(self.duration, self.bounce)
    }

    /// Perceptual `(duration, bounce)` -> `(omega_0, zeta)`.
    pub fn physical_params(&self) -> (f64, f64) {
        let kernel = self.kernel();
        (kernel.omega0, kernel.zeta)
    }

    /// Evaluates exact `(value, velocity, settled)` at elapsed time `t` in O(1): a few arithmetic
    /// and exponential operations, the kernel's closed form ([`Oscillator::state`]) and section
    /// 5.2's rest predicate ([`Oscillator::at_rest`]) at `t` itself. At rest it is exactly the
    /// target with no velocity, as it is for good once the decay passes its bound, and from a start
    /// that is already at rest or isn't finite.
    ///
    /// That is the lane [`Oscillator::lane`] caches for this start, sampled without searching for
    /// the lane's `settle` time; the two agree except within rounding of that time, where the
    /// lane's envelope bound can be met a hair before the predicate itself is.
    ///
    /// At `t <= 0` it is the start, as given (`retarget` hands a spring over exactly there), and
    /// so is a `t` that isn't finite, which has no place on the curve.
    pub fn evaluate(&self, t: f64) -> SpringSample {
        if t <= 0.0 || !t.is_finite() {
            return SpringSample {
                value: wrap_value(self.target + self.d0, self.wrap),
                velocity: self.v0,
                settled: self.d0.abs() <= 1e-12 && self.v0.abs() <= 1e-12,
            };
        }

        let kernel = self.kernel();
        let span = rest_measure(self.span);
        let resting =
            kernel.rests_from_start(self.d0, self.v0, span) || t >= kernel.decay_time();
        if !resting {
            let (d, v) = kernel.state(self.d0, self.v0, t);
            if !kernel.at_rest(d, v, t, span) {
                return SpringSample {
                    value: wrap_value(self.target + d, self.wrap),
                    velocity: v,
                    settled: false,
                };
            }
        }
        SpringSample {
            value: wrap_value(self.target, self.wrap),
            velocity: 0.0,
            settled: true,
        }
    }

    /// Retargets mid-flight at `t_cut`, inheriting exact live `(value, velocity)` with zero snap.
    pub fn retarget(&self, t_cut: f64, new_target: f64) -> Self {
        let now = self.evaluate(t_cut);
        Self::new(
            SpringState {
                value: now.value,
                velocity: now.velocity,
            },
            new_target,
            self.duration,
            self.bounce,
            self.wrap,
            self.span,
        )
    }
}

fn shortest_displacement(from: f64, target: f64, wrap: Option<f64>) -> f64 {
    let raw = from - target;
    match wrap.filter(|p| p.is_finite() && *p > 0.0) {
        Some(period) => {
            let half = period * 0.5;
            let mut m = (raw + half).rem_euclid(period) - half;
            if m == -half {
                m = half;
            }
            m
        }
        None => raw,
    }
}

fn wrap_value(v: f64, wrap: Option<f64>) -> f64 {
    match wrap.filter(|p| p.is_finite() && *p > 0.0) {
        Some(period) => v.rem_euclid(period),
        None => v,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn critically_damped_spring_never_overshoots_and_settles() {
        let spring = PhysicalSpring::smooth(
            SpringState { value: 0.0, velocity: 0.0 },
            1.0,
            0.55,
            1.0,
        );
        for step in 0..=200 {
            let s = spring.evaluate(step as f64 * 0.01);
            assert!(s.value >= -1e-9 && s.value <= 1.0 + 1e-9);
        }
        let end = spring.evaluate(2.0);
        assert!(end.settled);
        assert_eq!(end.value, 1.0);
        assert_eq!(end.velocity, 0.0);
    }

    #[test]
    fn bouncy_spring_overshoots_and_settles() {
        let spring = PhysicalSpring::new(
            SpringState { value: 0.0, velocity: 0.0 },
            1.0,
            0.6,
            0.35,
            None,
            1.0,
        );
        let mut peak = 0.0_f64;
        for step in 0..=200 {
            peak = peak.max(spring.evaluate(step as f64 * 0.01).value);
        }
        assert!(peak > 1.05, "expected overshoot, got peak={peak}");
        assert!(spring.evaluate(3.0).settled);
    }

    #[test]
    fn mid_flight_retarget_preserves_position_and_velocity_exactly() {
        let first = PhysicalSpring::smooth(
            SpringState { value: 0.0, velocity: 0.0 },
            10.0,
            0.8,
            10.0,
        );
        let cut = first.evaluate(0.15);
        assert!(cut.velocity > 1.0);
        let second = first.retarget(0.15, 0.0);
        let start2 = second.evaluate(0.0);
        assert!((start2.value - cut.value).abs() < 1e-12);
        assert!((start2.velocity - cut.velocity).abs() < 1e-12);
        // Continues briefly upward on inherited momentum before reversing smoothly
        let after = second.evaluate(0.01);
        assert!(after.value > cut.value);
    }

    #[test]
    fn angular_wrap_takes_shortest_arc_across_zero() {
        let spring = PhysicalSpring::new(
            SpringState { value: 355.0, velocity: 0.0 },
            5.0,
            0.6,
            0.0,
            Some(360.0),
            360.0,
        );
        assert!((spring.d0 - (-10.0)).abs() < 1e-9);
        let mid = spring.evaluate(0.15);
        assert!(mid.value > 355.0 || mid.value < 5.0, "should cross 0°, got {}", mid.value);
    }

    /// Section 5.2, step 4, overdamped: T = 1, b = -0.5 (zeta 2), a unit displacement from rest.
    /// At 0.92 s `e^(-zeta omega0 t)` is about 9.5e-6, so the spring is at rest there, though the
    /// slower root's exponent (what this spring once waited for) is still about 0.21 and the closed
    /// form still reads about 0.229.
    #[test]
    fn an_overdamped_spring_rests_once_its_decay_passes_the_bound() {
        let spring = PhysicalSpring::new(
            SpringState { value: 1.0, velocity: 0.0 },
            0.0,
            1.0,
            -0.5,
            None,
            1.0,
        );
        let (omega0, zeta) = spring.physical_params();
        assert_eq!((omega0, zeta), (2.0 * PI, 2.0));
        assert_eq!(spring.kernel().damping(), Damping::Over);
        let decay = (-zeta * omega0 * 0.92).exp();
        assert!(decay < REST_DECAY && decay > 9e-6, "{decay}");
        let slow_root = -zeta * omega0 + omega0 * (zeta * zeta - 1.0).sqrt();
        assert!((slow_root * 0.92).exp() > 0.2);
        let (d, v) = spring.kernel().state(1.0, 0.0, 0.92);
        assert!((d - 0.228920).abs() < 2e-6 && (v + 0.385403).abs() < 2e-6, "({d}, {v})");

        let rest = SpringSample { value: 0.0, velocity: 0.0, settled: true };
        assert_eq!(spring.evaluate(0.92), rest);
        for t in [1.0, 1.5, 3.0, 100.0] {
            assert_eq!(spring.evaluate(t), rest, "{t}");
        }
        // Just before the bound it is still on its way.
        let moving = spring.evaluate(0.9);
        assert!(!moving.settled && moving.value > 0.2, "{moving:?}");
        assert_eq!((moving.value, moving.velocity), spring.kernel().state(1.0, 0.0, 0.9));
    }

    /// Sampled on a grid, `evaluate` is the kernel's cached lane value for value, in every regime.
    #[test]
    fn evaluate_is_the_kernels_lane() {
        let regimes = [(1.0, -0.5), (0.8, -0.2), (0.6, 0.0), (0.5, 0.4), (1.2, 0.9)];
        let starts = [(1.0, 0.0, 0.0, 1.0), (2.5, -0.7, 1.0, 2.0), (-3.0, 4.0, 0.25, 10.0)];
        for (duration, bounce) in regimes {
            for (x0, v0, target, span) in starts {
                let spring = PhysicalSpring::new(
                    SpringState { value: x0, velocity: v0 },
                    target,
                    duration,
                    bounce,
                    None,
                    span,
                );
                let kernel = Oscillator::new(duration, bounce).unwrap();
                assert_eq!(spring.kernel(), kernel);
                let lane = kernel.lane(x0 - target, v0, span);
                assert!(lane.settle > 0.0 && lane.settle <= kernel.decay_time());
                for i in 1..=300 {
                    let t = f64::from(i) * 0.01;
                    let (d, v) = kernel.lane_at(&lane, t);
                    let settled = t >= lane.settle || kernel.at_rest(d, v, t, lane.span);
                    let want = if settled {
                        SpringSample { value: target, velocity: 0.0, settled: true }
                    } else {
                        SpringSample { value: target + d, velocity: v, settled: false }
                    };
                    assert_eq!(spring.evaluate(t), want, "T {duration} b {bounce} x0 {x0} t {t}");
                }
            }
        }
    }

    /// One sample is the closed form and the predicate at its own time; a start already at rest
    /// stays at rest (as its lane does, though the closed form drifts out of the bounds later);
    /// a start that isn't finite rests after its start; a time that isn't finite reads the start.
    #[test]
    fn a_single_sample_tests_the_predicate_at_its_time() {
        let rest = |target: f64| SpringSample { value: target, velocity: 0.0, settled: true };

        let spring = PhysicalSpring::new(
            SpringState { value: 2.5, velocity: -0.7 },
            1.0,
            0.5,
            0.4,
            None,
            2.0,
        );
        let kernel = spring.kernel();
        let mut moved = 0;
        for i in 1..=400 {
            let t = f64::from(i) * 0.005;
            let (d, v) = kernel.state(1.5, -0.7, t);
            let want = if kernel.at_rest(d, v, t, 2.0) {
                rest(1.0)
            } else {
                moved += 1;
                SpringSample { value: 1.0 + d, velocity: v, settled: false }
            };
            assert_eq!(spring.evaluate(t), want, "t {t}");
        }
        assert!(moved > 0 && moved < 400, "{moved}");

        // Within the bounds at its start (|v| = 9e-4 <= 1e-3 span / T), this bouncy spring's
        // closed form swings out to |d| = 1.2e-4 > 1e-4 a quarter period later; it stays at rest.
        let still = PhysicalSpring::new(
            SpringState { value: 0.0, velocity: 9e-4 },
            0.0,
            1.0,
            0.9,
            None,
            1.0,
        );
        let kernel = still.kernel();
        assert_eq!(kernel.lane(0.0, 9e-4, 1.0).settle, 0.0);
        let (d, v) = kernel.state(0.0, 9e-4, 0.25);
        assert!(!kernel.at_rest(d, v, 0.25, 1.0), "({d}, {v})");
        for t in [0.01, 0.25, 0.5, 1.0] {
            assert_eq!(still.evaluate(t), rest(0.0), "{t}");
        }

        // A start that isn't finite: the start as given at t = 0, at rest after it.
        let lost = PhysicalSpring::new(
            SpringState { value: f64::NAN, velocity: 0.0 },
            3.0,
            0.6,
            0.0,
            None,
            1.0,
        );
        assert!(lost.evaluate(0.0).value.is_nan() && !lost.evaluate(0.0).settled);
        assert_eq!(lost.evaluate(0.3), rest(3.0));

        // A time that isn't finite, or isn't after the start, reads the start.
        let start = spring.evaluate(0.0);
        assert_eq!(start, SpringSample { value: 2.5, velocity: -0.7, settled: false });
        for t in [-1.0, f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert_eq!(spring.evaluate(t), start, "{t}");
        }
    }

    #[test]
    fn the_kernel_takes_the_spec_range() {
        assert_eq!(Oscillator::new(0.4, 0.0).unwrap().damping(), Damping::Critical);
        assert_eq!(Oscillator::new(0.4, 0.3).unwrap().damping(), Damping::Under);
        let out_of_range = [
            (0.0, 0.0),
            (-1.0, 0.0),
            (f64::NAN, 0.0),
            (f64::INFINITY, 0.0),
            (1.0, -1.0),
            (1.0, 0.96),
            (1.0, f64::NAN),
        ];
        for (t, b) in out_of_range {
            assert!(Oscillator::new(t, b).is_none(), "{t} {b}");
        }
        assert_eq!(Oscillator::new(1.0, MAX_BOUNCE).map(|k| k.damping()), Some(Damping::Under));
        assert_eq!(rest_span(Some(2.0), Some(2.0)), MIN_SPAN);
        assert_eq!(rest_span(Some(0.0), Some(4.0)), 4.0);
        assert_eq!(rest_span(None, Some(2.0)), 1.0);
    }
}
