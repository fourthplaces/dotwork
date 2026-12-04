//! Analytic velocity-preserving springs and the `Enter / Change / Exit` motion cascade
//! (docs/skin-dsl-and-springs.md, sections 5.2 and 5.3).
//!
//! [`PhysicalSpring`] is the damped harmonic oscillator a `dotwork.skin/v1` motion
//! `{ "kind": "spring", "duration": T, "bounce": b }` means, solved in closed form: any elapsed time
//! is O(1), and an interruption hands its exact position and velocity to the next spring. Legacy
//! `look.json` curves (`"curve": "spring(0.4)"`) are not this: they stay [`crate::Curve::Spring`],
//! the engine's 1D curve, so every vector in libs/bridge/states.vectors.json keeps passing.
//!
//! [`MotionTree::resolve`] is the one resolution function for which motion a moving value takes:
//! a node's per-target override, then its own slots, then its ancestors', then the skin defaults.
//! Brushwork's own phase records (`NodeTransitionConfig` in dotwork-schema) lower into the same tree
//! ([`TransitionSlots::from_brushwork`], [`MotionTree::from_book`]).

use std::collections::BTreeMap;
use std::f64::consts::PI;

use dotwork_schema::book::{
    BookDocument, BookHold, ChangeTransition, NodeTransitionConfig, PhaseTransitionKind, PhaseTransitionOverride, WindMode,
};

use crate::curves::Curve;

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

/// A spring from its perceptual duration and bounce (Apple's `Spring(duration:bounce:)`):
/// `omega0 = 2 pi / T`, `zeta = 1 - b` for `b >= 0` and `1 / (1 + b)` for `b < 0`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PhysicalSpring {
    pub duration: f64,
    pub bounce: f64,
    pub omega0: f64,
    pub zeta: f64,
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

impl PhysicalSpring {
    /// `None` unless `duration` is finite and positive and `bounce` is in `(-1, 0.95]`.
    pub fn new(duration: f64, bounce: f64) -> Option<Self> {
        if !(duration.is_finite() && duration > 0.0 && bounce.is_finite() && bounce > -1.0 && bounce <= MAX_BOUNCE) {
            return None;
        }
        let zeta = if bounce >= 0.0 { 1.0 - bounce } else { 1.0 / (1.0 + bounce) };
        Some(Self { duration, bounce, omega0: 2.0 * PI / duration, zeta })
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
    /// forms of section 5.2, before the rest predicate (see [`PhysicalSpring::lane_at`]).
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
                (e * (a * cos + b * sin), e * ((b * wd - z * w * a) * cos - (a * wd + z * w * b) * sin))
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
    /// `|v| <= 1e-3 span / T`, or `e^(-zeta omega0 t) < 1e-5`.
    pub fn at_rest(&self, d: f64, v: f64, t: f64, span: f64) -> bool {
        let near = d.abs() <= REST_DISPLACEMENT * span && v.abs() <= REST_VELOCITY * span / self.duration;
        near || (-self.zeta * self.omega0 * t).exp() < REST_DECAY
    }

    /// When `e^(-zeta omega0 t)` falls below `1e-5`: at rest from then on, whatever the state.
    pub fn decay_time(&self) -> f64 {
        (1.0 / REST_DECAY).ln() / (self.zeta * self.omega0)
    }

    /// A lane starting `(d0, v0)` from its target, measured against `span`.
    ///
    /// Its `settle` is the earliest of the decay time and the time from which the envelopes of
    /// `|d|` and `|v|` stay within the predicate's bounds: from `settle` on, the predicate holds
    /// at every time. (It may hold earlier too; [`PhysicalSpring::lane_at`] shows the target
    /// whenever it does.) A pure function of the spring and its start: every frame rate and every
    /// seek agree on it.
    pub fn lane(&self, d0: f64, v0: f64, span: f64) -> SpringLane {
        let span = if span.is_finite() { span.max(MIN_SPAN) } else { 1.0 };
        let settle = if !d0.is_finite() || !v0.is_finite() || self.at_rest(d0, v0, 0.0, span) {
            0.0
        } else {
            self.envelope_time(d0, v0, span).min(self.decay_time())
        };
        SpringLane { d0, v0, span, settle }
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
                let peak = |c0: f64, c1: f64| if c1 > 0.0 { (1.0 / w - c0 / c1).max(0.0) } else { 0.0 };
                let td = falls_within(&d, eps_d, peak(a.abs(), b.abs()), cap);
                td.max(falls_within(&v, eps_v, peak((b - w * a).abs(), w * b.abs()), cap))
            }
            Damping::Over => {
                let gamma = w * (self.zeta * self.zeta - 1.0).sqrt();
                let (r1, r2) = (-self.zeta * w + gamma, -self.zeta * w - gamma);
                let c1 = (v0 - r2 * d0) / (r1 - r2);
                let c2 = d0 - c1;
                let d = |t: f64| c1.abs() * (r1 * t).exp() + c2.abs() * (r2 * t).exp();
                let v = |t: f64| (c1 * r1).abs() * (r1 * t).exp() + (c2 * r2).abs() * (r2 * t).exp();
                falls_within(&d, eps_d, 0.0, cap).max(falls_within(&v, eps_v, 0.0, cap))
            }
        }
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

/// `delta` moved by whole periods into `(-period / 2, period / 2]`: the shorter way round. A
/// period that isn't finite and positive leaves `delta` alone.
pub fn shortest_delta(delta: f64, period: f64) -> f64 {
    if !(period.is_finite() && period > 0.0) || !delta.is_finite() {
        return delta;
    }
    let r = delta.rem_euclid(period);
    if r > period / 2.0 {
        r - period
    } else {
        r
    }
}

// MARK: - Motion specs and the cascade

/// The field a Brushwork fluid motion carries dots with: an enter/exit phase (`fade`, or `wind`
/// with its `windMode`, or a kind a newer book names) or a registered change family (`River`,
/// `Whirl`, ...) with its property values. The schema's own Brushwork records, as written.
#[derive(Clone, Debug, PartialEq)]
pub enum FluidField {
    Phase { kind: PhaseTransitionKind, wind_mode: Option<WindMode> },
    Change(ChangeTransition),
}

/// How a value moves when a triggered change (a cue, a state change, a scene switch) sets a new
/// target (section 5.3).
#[derive(Clone, Debug, PartialEq, Default)]
pub enum MotionSpec {
    /// Take the motion from the next level of the cascade.
    #[default]
    Inherit,
    /// Jump at once.
    Cut,
    /// A [`PhysicalSpring`] carrying position and velocity, after `delay` seconds.
    Spring { duration: f64, bounce: f64, delay: f64 },
    /// A geometric curve over `duration` seconds after `delay` (restarts from rest).
    Curve { curve: Curve, duration: f64, delay: f64 },
    /// Brushwork moves dots through a fluid field. `duration: None` takes the duration of the next
    /// motion up the cascade that has one (a Brushwork phase with no duration inherits it).
    Fluid { field: FluidField, duration: Option<f64>, delay: f64 },
    /// Brushwork moves dots along a path, `spread` across it and `stagger` seconds apart.
    Path { path_id: String, spread: f64, stagger: f64, duration: f64, delay: f64 },
}

impl MotionSpec {
    /// A spring motion, or `None` when `duration` or `bounce` is out of range (see
    /// [`PhysicalSpring::new`]) or `delay` is negative or not finite.
    pub fn spring(duration: f64, bounce: f64, delay: f64) -> Option<Self> {
        PhysicalSpring::new(duration, bounce)?;
        (delay.is_finite() && delay >= 0.0).then_some(Self::Spring { duration, bounce, delay })
    }

    pub fn is_inherit(&self) -> bool {
        matches!(self, Self::Inherit)
    }

    /// The motion's duration in seconds, when it has one.
    pub fn duration(&self) -> Option<f64> {
        match self {
            Self::Spring { duration, .. } | Self::Curve { duration, .. } | Self::Path { duration, .. } => Some(*duration),
            Self::Fluid { duration, .. } => *duration,
            Self::Inherit | Self::Cut => None,
        }
    }

    /// One Brushwork enter/exit phase: `inherit` inherits, `cut` cuts, anything else (`fade`,
    /// `wind`, a newer kind) is a fluid phase with the phase's own duration and delay.
    pub fn from_brushwork_phase(phase: &PhaseTransitionOverride) -> Self {
        match phase.kind {
            PhaseTransitionKind::Inherit => Self::Inherit,
            PhaseTransitionKind::Cut => Self::Cut,
            _ => Self::Fluid {
                field: FluidField::Phase { kind: phase.kind.clone(), wind_mode: phase.wind_mode.clone() },
                duration: phase.duration,
                delay: phase.delay.unwrap_or(0.0),
            },
        }
    }
}

/// Which way a value takes part in a change from A to B.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Phase {
    /// Absent in A, present in B.
    Enter,
    /// Present in both.
    Change,
    /// Present in A, absent in B.
    Exit,
}

impl Phase {
    /// The phase of something A does or doesn't name and B does or doesn't name. Named by
    /// neither, it changes (toward whatever shows without it).
    pub fn of(in_from: bool, in_to: bool) -> Self {
        match (in_from, in_to) {
            (false, true) => Self::Enter,
            (true, false) => Self::Exit,
            _ => Self::Change,
        }
    }
}

/// A node's `enter`, `change` and `exit` motions (each defaults to [`MotionSpec::Inherit`]).
#[derive(Clone, Debug, PartialEq, Default)]
pub struct TransitionSlots {
    pub enter: MotionSpec,
    pub change: MotionSpec,
    pub exit: MotionSpec,
}

impl TransitionSlots {
    /// The same motion for every phase.
    pub fn all(motion: MotionSpec) -> Self {
        Self { enter: motion.clone(), change: motion.clone(), exit: motion }
    }

    pub fn get(&self, phase: Phase) -> &MotionSpec {
        match phase {
            Phase::Enter => &self.enter,
            Phase::Change => &self.change,
            Phase::Exit => &self.exit,
        }
    }

    /// A Brushwork `NodeTransitionConfig`: its `enter` and `exit` phases, and its `change` family
    /// as a fluid change; a phase it leaves out inherits.
    pub fn from_brushwork(config: &NodeTransitionConfig) -> Self {
        let phase = |p: &Option<PhaseTransitionOverride>| p.as_ref().map_or(MotionSpec::Inherit, MotionSpec::from_brushwork_phase);
        Self {
            enter: phase(&config.enter),
            exit: phase(&config.exit),
            change: config.change.as_ref().map_or(MotionSpec::Inherit, |c| MotionSpec::Fluid {
                field: FluidField::Change(c.clone()),
                duration: None,
                delay: 0.0,
            }),
        }
    }
}

/// One node of a motion tree: a LayerThing layer, a pass, a Brushwork entity.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct MotionNode {
    pub id: String,
    /// The index of the parent node in [`MotionTree::nodes`].
    pub parent: Option<usize>,
    pub transitions: TransitionSlots,
    /// Slots for changes heading to one target (a state or scene id).
    pub state_overrides: BTreeMap<String, TransitionSlots>,
}

/// Nodes with parents, and the skin's default slots.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct MotionTree {
    pub nodes: Vec<MotionNode>,
    pub defaults: TransitionSlots,
}

impl MotionTree {
    /// The index of the first node with this id.
    pub fn index(&self, id: &str) -> Option<usize> {
        self.nodes.iter().position(|n| n.id == id)
    }

    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty() && self.defaults == TransitionSlots::default()
    }

    /// `resolve_motion(node, target, phase)`: the node's override for `target`, its own slot, then
    /// the same on each ancestor in turn, then `defaults[phase]`, then `defaults.change`. Never
    /// [`MotionSpec::Inherit`]: with nothing declared anywhere the change is an implicit
    /// [`MotionSpec::Cut`]. A fluid motion with no duration takes the duration of the next motion
    /// up the same climb that has one. A parent index that loops back or points past the list ends
    /// the climb.
    pub fn resolve(&self, node: Option<usize>, target: &str, phase: Phase) -> MotionSpec {
        let mut climb = self.climb(node, target, phase).into_iter();
        let Some(first) = climb.next() else {
            return MotionSpec::Cut;
        };
        let mut motion = first.clone();
        if let MotionSpec::Fluid { duration, .. } = &mut motion {
            if duration.is_none() {
                *duration = climb.find_map(MotionSpec::duration);
            }
        }
        motion
    }

    /// Every declared (non-inherit) motion for `phase` heading to `target`, nearest first.
    fn climb(&self, node: Option<usize>, target: &str, phase: Phase) -> Vec<&MotionSpec> {
        let mut out = Vec::new();
        let mut at = node;
        let mut hops = 0;
        while let Some(n) = at.and_then(|i| self.nodes.get(i)) {
            if let Some(slots) = n.state_overrides.get(target) {
                out.push(slots.get(phase));
            }
            out.push(n.transitions.get(phase));
            hops += 1;
            if hops > self.nodes.len() {
                break;
            }
            at = n.parent;
        }
        out.push(self.defaults.get(phase));
        out.push(&self.defaults.change);
        out.retain(|m| !m.is_inherit());
        out
    }

    /// A Brushwork book's tree: a node per entity (by entity id) with its own slots, overridden
    /// per scene by the slots on the scene's hold of that entity (found at any depth), keyed by the
    /// scene's index in decimal (`"0"`, `"1"`, ...: the book addresses scenes by index, as
    /// [`BookDocument::transition_for`] does). `canvas` is the canvas-wide slots every entity
    /// falls back to.
    pub fn from_book(book: &BookDocument, canvas: TransitionSlots) -> Self {
        let nodes = book
            .entities
            .iter()
            .map(|(id, entity)| {
                let mut state_overrides = BTreeMap::new();
                for (i, scene) in book.scenes.iter().enumerate() {
                    let hold: Option<&BookHold> = scene.hold(id);
                    if let Some(config) = hold.and_then(|h| h.transition.as_ref()) {
                        state_overrides.insert(i.to_string(), TransitionSlots::from_brushwork(config));
                    }
                }
                MotionNode {
                    id: id.to_owned(),
                    parent: None,
                    transitions: entity.transition.as_ref().map(TransitionSlots::from_brushwork).unwrap_or_default(),
                    state_overrides,
                }
            })
            .collect();
        Self { nodes, defaults: canvas }
    }
}
