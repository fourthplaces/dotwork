//! Small motion for the controls themselves: a value that springs or eases toward a target,
//! kept by key across renders. A control asks for its value each render; while it's still
//! moving, the window draws another frame. Under Reduce Motion everything lands at once.

use std::cell::RefCell;
use std::collections::HashMap;
use std::time::Instant;

/// How a value moves to a new target.
#[derive(Clone, Copy, Debug)]
pub enum Motion {
    /// Stiffness, damping, mass, from rest.
    Spring { k: f64, c: f64, m: f64 },
    /// A tween over seconds with the CSS cubic-bezier `ease`.
    Ease { secs: f64, ease: [f64; 4] },
}

impl Motion {
    /// A spring by its perceived duration and bounce, the way Motion maps them.
    pub fn spring(visual_duration: f64, bounce: f64) -> Self {
        let w = std::f64::consts::TAU / (visual_duration.max(0.05) * 1.2);
        let k = w * w;
        Self::Spring { k, c: 2. * (1. - bounce).clamp(0.05, 1.) * k.sqrt(), m: 1. }
    }

    pub fn physics(k: f64, c: f64, m: f64) -> Self {
        Self::Spring { k, c, m }
    }

    pub fn ease(secs: f64, ease: [f64; 4]) -> Self {
        Self::Ease { secs, ease }
    }

    /// Progress at `t` seconds, and whether it has settled.
    fn at(self, t: f64) -> (f64, bool) {
        match self {
            Self::Ease { secs, ease: [a, b, c, d] } => {
                if t >= secs {
                    return (1., true);
                }
                (dotwork_player_ffi::Curve::Cubic(a, b, c, d).eval(t / secs), false)
            }
            Self::Spring { k, c, m } => {
                let p = spring(t, k, c, m);
                // Settled within 0.5% (ln 200 over the decay rate), as DialKit times its springs.
                (p, t >= settle(k, c, m))
            }
        }
    }
}

/// Position of a spring released from rest at 0 toward 1, `t` seconds in.
pub fn spring(t: f64, k: f64, c: f64, m: f64) -> f64 {
    let w0 = (k / m).sqrt();
    let zeta = c / (2. * (k * m).sqrt());
    if zeta < 0.9999 {
        let wd = w0 * (1. - zeta * zeta).sqrt();
        1. - (-zeta * w0 * t).exp() * ((wd * t).cos() + zeta * w0 / wd * (wd * t).sin())
    } else if zeta <= 1.0001 {
        1. - (-w0 * t).exp() * (1. + w0 * t)
    } else {
        let s = (zeta * zeta - 1.).sqrt();
        let (r1, r2) = (-w0 * (zeta - s), -w0 * (zeta + s));
        1. - (r2 * (r1 * t).exp() - r1 * (r2 * t).exp()) / (r2 - r1)
    }
}

/// Seconds until a spring stays within 0.5% of its target.
pub fn settle(k: f64, c: f64, m: f64) -> f64 {
    let w0 = (k / m).sqrt();
    let zeta = c / (2. * (k * m).sqrt());
    let decay = if zeta < 1. { zeta * w0 } else { w0 * (zeta - (zeta * zeta - 1.).sqrt()) };
    (200f64.ln() / decay.max(1e-6)).clamp(0.05, 10.)
}

/// How fast every control's motion runs against the timings written at each call site, which
/// follow DialKit's. Timmy: "Double the speed of any animations in the UI" (chat, 2026-12-07).
const SPEED: f64 = 2.;

struct Anim {
    from: f32,
    to: f32,
    start: Instant,
    motion: Motion,
    done: bool,
}

thread_local! {
    static ANIMS: RefCell<HashMap<String, Anim>> = RefCell::new(HashMap::new());
    /// Something drawn this frame is still moving.
    static MOVING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Whether anything drawn since the last call is still moving, so the window should draw again.
pub fn take_moving() -> bool {
    MOVING.replace(false)
}

fn reduce_motion() -> bool {
    objc2_app_kit::NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion()
}

fn current(a: &Anim, now: Instant) -> (f32, bool) {
    if a.done {
        return (a.to, true);
    }
    let (p, settled) = a.motion.at((now - a.start).as_secs_f64() * SPEED);
    if settled { (a.to, true) } else { (a.from + (a.to - a.from) * p as f32, false) }
}

/// The value at `key` moving toward `target` with `motion`. The first time a key is seen it
/// starts at its target. While it moves, [`take_moving`] says so.
pub fn animate(key: &str, target: f32, motion: Motion) -> f32 {
    let now = Instant::now();
    let (value, moving) = ANIMS.with_borrow_mut(|anims| {
        let a = anims.entry(key.to_owned()).or_insert(Anim { from: target, to: target, start: now, motion, done: true });
        if (a.to - target).abs() > f32::EPSILON {
            let (at, _) = current(a, now);
            *a = Anim { from: at, to: target, start: now, motion, done: reduce_motion() };
        }
        let (v, settled) = current(a, now);
        a.done = settled;
        (v, !settled)
    });
    if moving {
        MOVING.set(true);
    }
    value
}

/// Put the value at `key` straight at `value`, ending any motion.
pub fn jump(key: &str, value: f32) {
    let now = Instant::now();
    ANIMS.with_borrow_mut(|anims| {
        anims.insert(key.to_owned(), Anim { from: value, to: value, start: now, motion: Motion::spring(0.2, 0.), done: true });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn springs_reach_the_target() {
        for (k, c, m) in [(300., 25., 0.8), (100., 10., 1.), (200., 40., 1.), (50., 30., 1.)] {
            // The envelope is within 0.5%; the wave under it can sit a little outside.
            assert!((spring(settle(k, c, m), k, c, m) - 1.).abs() < 0.01, "{k} {c} {m}");
            assert!(spring(0., k, c, m).abs() < 1e-9);
        }
    }

    #[test]
    fn bounce_overshoots() {
        let Motion::Spring { k, c, m } = Motion::spring(0.35, 0.3) else { unreachable!() };
        let peak = (0..200).map(|i| spring(i as f64 * 0.005, k, c, m)).fold(0., f64::max);
        assert!(peak > 1.02);
    }
}
