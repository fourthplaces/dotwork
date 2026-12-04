//! Closed-form analytic velocity-preserving damped harmonic oscillator (`PhysicalSpring`).
//!
//! 100% pure and O(1) at arbitrary timestamps `t >= 0` (no fixed-timestep integration drift),
//! matching Apple WWDC 2023 perceptual `(duration, bounce)` parameterization while carrying
//! live `(value, velocity)` across mid-flight interruptions.

use std::f64::consts::TAU;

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

    /// Perceptual `(duration, bounce)` -> `(omega_0, zeta)`.
    pub fn physical_params(&self) -> (f64, f64) {
        let omega0 = TAU / self.duration;
        let zeta = if self.bounce >= 0.0 {
            1.0 - self.bounce
        } else {
            1.0 / (1.0 + self.bounce)
        };
        (omega0, zeta)
    }

    /// Evaluates exact `(value, velocity, settled)` at elapsed time `t >= 0` in O(1).
    pub fn evaluate(&self, t: f64) -> SpringSample {
        if t <= 0.0 || !t.is_finite() {
            return SpringSample {
                value: wrap_value(self.target + self.d0, self.wrap),
                velocity: self.v0,
                settled: self.d0.abs() <= 1e-12 && self.v0.abs() <= 1e-12,
            };
        }

        let (omega0, zeta) = self.physical_params();
        let (d, v, env) = if (zeta - 1.0).abs() < 1e-6 {
            // Critically damped
            let a = self.d0;
            let b = self.v0 + omega0 * self.d0;
            let e = (-omega0 * t).exp();
            let d = (a + b * t) * e;
            let v = (b - omega0 * (a + b * t)) * e;
            (d, v, e)
        } else if zeta < 1.0 {
            // Underdamped (bouncy)
            let wd = omega0 * (1.0 - zeta * zeta).sqrt();
            let a = self.d0;
            let b = (self.v0 + zeta * omega0 * self.d0) / wd;
            let e = (-zeta * omega0 * t).exp();
            let (s, c) = (wd * t).sin_cos();
            let d = e * (a * c + b * s);
            let v = e * ((b * wd - zeta * omega0 * a) * c - (a * wd + zeta * omega0 * b) * s);
            (d, v, e)
        } else {
            // Overdamped (heavy / viscous)
            let gamma = omega0 * (zeta * zeta - 1.0).sqrt();
            let r1 = -zeta * omega0 + gamma;
            let r2 = -zeta * omega0 - gamma;
            let c1 = (self.v0 - r2 * self.d0) / (r1 - r2);
            let c2 = self.d0 - c1;
            let e1 = (r1 * t).exp();
            let e2 = (r2 * t).exp();
            let d = c1 * e1 + c2 * e2;
            let v = c1 * r1 * e1 + c2 * r2 * e2;
            (d, v, e1.max(e2))
        };

        let pos_eps = 1e-4 * self.span;
        let vel_eps = 1e-3 * self.span / self.duration;
        let settled = (d.abs() <= pos_eps && v.abs() <= vel_eps) || env < 1e-5;
        if settled {
            SpringSample {
                value: wrap_value(self.target, self.wrap),
                velocity: 0.0,
                settled: true,
            }
        } else {
            SpringSample {
                value: wrap_value(self.target + d, self.wrap),
                velocity: v,
                settled: false,
            }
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
}
