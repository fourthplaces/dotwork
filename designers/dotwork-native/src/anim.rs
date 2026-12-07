//! Small motion for the controls themselves: a value that springs or eases toward a target,
//! kept by key across renders. A control asks for its value each render; while it's still
//! moving, the window draws another frame. Under Reduce Motion everything lands at once.

use std::cell::RefCell;
use std::collections::HashMap;
use std::time::Instant;

/// The shortest duration a spring is built from, in seconds, so a zero can't divide.
const MIN_VISUAL_DURATION: f64 = 0.05;
/// How a duration and bounce become a spring: the spring's period is this many durations
/// long, and a full bounce still leaves this much damping.
const PERIOD_PER_DURATION: f64 = 1.2;
const MIN_DAMPING_RATIO: f64 = 0.05;

/// A damping ratio between these counts as critical. The other two formulas divide by a
/// number that nears zero there.
const UNDERDAMPED_BELOW: f64 = 0.9999;
const OVERDAMPED_ABOVE: f64 = 1.0001;

/// A spring has settled within one part in this many of its travel: 0.5%.
const SETTLE_PARTS: f64 = 200.;
/// The slowest decay rate `settle` divides by, so a spring with no damping can't divide by zero.
const MIN_DECAY: f64 = 1e-6;
/// The shortest and longest `settle` answers, in seconds.
const SETTLE_SECS: (f64, f64) = (0.05, 10.);

/// A stepped spring has landed once it's within this share of its leg from the target (0.5%)
/// and slower than `LANDED_SPEED` of the leg a second.
const LANDED_WITHIN: f64 = 1. / SETTLE_PARTS;
const LANDED_SPEED: f64 = 0.05;
/// The shortest leg used to scale landing, so a tiny move still lands.
const MIN_SPAN: f64 = 1e-3;
/// The most time one frame moves a spring, in seconds, however long the gap before it.
const MAX_GAP: f64 = 0.1;
/// The slice of time a spring is stepped by, in seconds.
const SLICE: f64 = 1. / 600.;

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
        let w = std::f64::consts::TAU / (visual_duration.max(MIN_VISUAL_DURATION) * PERIOD_PER_DURATION);
        let k = w * w;
        Self::Spring { k, c: 2. * (1. - bounce).clamp(MIN_DAMPING_RATIO, 1.) * k.sqrt(), m: 1. }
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
    if zeta < UNDERDAMPED_BELOW {
        let wd = w0 * (1. - zeta * zeta).sqrt();
        1. - (-zeta * w0 * t).exp() * ((wd * t).cos() + zeta * w0 / wd * (wd * t).sin())
    } else if zeta <= OVERDAMPED_ABOVE {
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
    (SETTLE_PARTS.ln() / decay.max(MIN_DECAY)).clamp(SETTLE_SECS.0, SETTLE_SECS.1)
}

/// How fast every control's motion runs against the timings written at each call site, which
/// follow DialKit's. Timmy: "Double the speed of any animations in the UI" (chat, 2026-12-07).
const SPEED: f64 = 2.;

/// One value on its way to `to`. A spring carries its position and velocity, so a new target
/// bends the motion instead of restarting it from rest, as Motion (and so DialKit) does.
struct Anim {
    from: f32,
    to: f32,
    start: Instant,
    motion: Motion,
    done: bool,
    pos: f64,
    vel: f64,
    /// When a spring was last stepped.
    last: Instant,
    /// The distance this leg set out to cover, which scales when it counts as landed.
    span: f64,
}

/// The motion a value at rest holds until it's given a target. It never plays.
fn rest_motion() -> Motion {
    Motion::spring(0.2, 0.)
}

impl Anim {
    fn at_rest(value: f32, now: Instant) -> Self {
        Self { from: value, to: value, start: now, motion: rest_motion(), done: true, pos: f64::from(value), vel: 0., last: now, span: 1. }
    }

    /// Head for `target` from wherever the value is now, keeping a spring's speed. `instant`
    /// lands it at once, for Reduce Motion.
    fn retarget(&mut self, target: f32, motion: Motion, now: Instant, instant: bool) {
        let at = self.step(now);
        if instant || matches!(motion, Motion::Ease { .. }) {
            self.vel = 0.;
        }
        let span = f64::from((target - at).abs()).max(MIN_SPAN);
        *self = Self { from: at, to: target, start: now, motion, done: false, pos: f64::from(at), last: now, span, ..*self };
        if instant {
            self.land();
        }
    }

    fn land(&mut self) {
        self.done = true;
        self.pos = f64::from(self.to);
        self.vel = 0.;
    }

    /// Bring the value up to `now` and return it.
    fn step(&mut self, now: Instant) -> f32 {
        if self.done {
            return self.to;
        }
        match self.motion {
            Motion::Ease { .. } => {
                let (p, settled) = self.motion.at((now - self.start).as_secs_f64() * SPEED);
                if settled {
                    self.land();
                } else {
                    self.pos = f64::from(self.from) + f64::from(self.to - self.from) * p;
                }
            }
            Motion::Spring { k, c, m } => {
                // Small fixed slices keep a stiff spring stable at any frame rate. A long gap (a
                // hidden window) moves it at most a tenth of a second.
                let mut left = now.saturating_duration_since(self.last).as_secs_f64().min(MAX_GAP) * SPEED;
                self.last = now;
                let to = f64::from(self.to);
                while left > 0. {
                    let dt = left.min(SLICE);
                    self.vel += (-k * (self.pos - to) - c * self.vel) / m * dt;
                    self.pos += self.vel * dt;
                    left -= dt;
                }
                if (self.pos - to).abs() < self.span * LANDED_WITHIN && self.vel.abs() < self.span * LANDED_SPEED {
                    self.land();
                }
            }
        }
        if self.done { self.to } else { self.pos as f32 }
    }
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

/// The value at `key` moving toward `target` with `motion`. The first time a key is seen it
/// starts at its target. While it moves, [`take_moving`] says so.
pub fn animate(key: &str, target: f32, motion: Motion) -> f32 {
    let now = Instant::now();
    let (value, moving) = ANIMS.with_borrow_mut(|anims| {
        let a = anims.entry(key.to_owned()).or_insert_with(|| Anim::at_rest(target, now));
        if (a.to - target).abs() > f32::EPSILON {
            a.retarget(target, motion, now, reduce_motion());
        }
        let v = a.step(now);
        (v, !a.done)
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
        anims.insert(key.to_owned(), Anim::at_rest(value, now));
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

    /// Step `a` every frame at 120 Hz for `secs`, returning where it ends.
    fn run(a: &mut Anim, t0: Instant, from: f64, secs: f64) -> f32 {
        let mut v = 0.;
        let frames = (secs * 120.).round() as u32;
        for i in 1..=frames {
            v = a.step(t0 + std::time::Duration::from_secs_f64(from + f64::from(i) / 120.));
        }
        v
    }

    #[test]
    fn a_spring_from_rest_follows_the_closed_form() {
        let t0 = Instant::now();
        let motion = Motion::physics(300., 25., 0.8);
        let Motion::Spring { k, c, m } = motion else { unreachable!() };
        let mut a = Anim::at_rest(0., t0);
        a.retarget(1., motion, t0, false);
        // 0.05 s of wall time is 0.1 s of spring time at SPEED 2.
        let v = run(&mut a, t0, 0., 0.05);
        assert!((f64::from(v) - spring(0.1, k, c, m)).abs() < 0.01, "{v}");
        run(&mut a, t0, 0.05, 2.);
        assert!(a.done && a.to == 1.);
    }

    #[test]
    fn a_retarget_keeps_the_speed() {
        let t0 = Instant::now();
        let motion = Motion::physics(300., 25., 0.8);
        let mut a = Anim::at_rest(0., t0);
        a.retarget(1., motion, t0, false);
        let before = run(&mut a, t0, 0., 0.03);
        let speed = a.vel;
        assert!(speed > 1.);
        // Sent further on mid-flight: it carries on from where it was, at the speed it had.
        let t = t0 + std::time::Duration::from_secs_f64(0.03);
        a.retarget(2., motion, t, false);
        assert_eq!(a.vel, speed);
        assert!((a.step(t) - before).abs() < 1e-6);
        let next = run(&mut a, t, 0., 1. / 120.);
        assert!(next > before);
    }

    #[test]
    fn reduce_motion_lands_at_once() {
        let t0 = Instant::now();
        let mut a = Anim::at_rest(0., t0);
        a.retarget(1., Motion::spring(0.35, 0.1), t0, true);
        assert!(a.done && a.step(t0) == 1. && a.vel == 0.);
    }
}
