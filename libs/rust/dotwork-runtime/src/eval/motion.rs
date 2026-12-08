//! Analytic velocity-preserving springs and the `Enter / Change / Exit` motion cascade
//! (docs/skin-dsl-and-springs.md, sections 5.2 and 5.3).
//!
//! [`PhysicalSpring`] is the damped harmonic oscillator a `dotwork.skin/v1` motion
//! `{ "kind": "spring", "duration": T, "bounce": b }` means, solved in closed form: any elapsed time
//! is O(1), and an interruption hands its exact position and velocity to the next spring. Its math
//! is dotwork-core's shared kernel ([`crate::core::spring::Oscillator`]: the closed forms, the
//! rest predicate and the lane), which `crate::core::PhysicalSpring` evaluates through too; the
//! rest constants, [`Damping`], [`SpringLane`] and [`rest_span`] are core's, re-exported here.
//! Legacy `look.json` curves (`"curve": "spring(0.4)"`) are not this: they stay
//! [`crate::eval::Curve::Spring`], the engine's 1D curve, so every vector in
//! libs/bridge/states.vectors.json keeps passing.
//!
//! [`MotionTree::resolve`] is the one resolution function for which motion a moving value takes:
//! a node's per-target override, then its own slots, then its ancestors', then the skin defaults.
//! Brushwork's own phase records (`NodeTransitionConfig` in dotwork-schema) lower into the same tree
//! ([`TransitionSlots::from_brushwork`], [`MotionTree::from_book`]).

use std::collections::BTreeMap;

use crate::core::spring::Oscillator;
use crate::schema::book::{
    BookDocument, BookHold, ChangeTransition, NodeTransitionConfig, PhaseTransitionKind, PhaseTransitionOverride, WindMode,
};

use crate::eval::curves::Curve;

pub use crate::core::spring::{
    rest_span, Damping, SpringLane, MAX_BOUNCE, MIN_SPAN, REST_DECAY, REST_DISPLACEMENT, REST_VELOCITY,
};

/// A spring from its perceptual duration and bounce (Apple's `Spring(duration:bounce:)`):
/// `omega0 = 2 pi / T`, `zeta = 1 - b` for `b >= 0` and `1 / (1 + b)` for `b < 0`. Every method
/// is the shared kernel's ([`PhysicalSpring::kernel`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PhysicalSpring {
    pub duration: f64,
    pub bounce: f64,
    pub omega0: f64,
    pub zeta: f64,
}

impl PhysicalSpring {
    /// `None` unless `duration` is finite and positive and `bounce` is in `(-1, 0.95]`.
    pub fn new(duration: f64, bounce: f64) -> Option<Self> {
        let kernel = Oscillator::new(duration, bounce)?;
        Some(Self { duration, bounce, omega0: kernel.omega0, zeta: kernel.zeta })
    }

    /// dotwork-core's kernel for this spring's `duration`, `omega0` and `zeta`.
    pub fn kernel(&self) -> Oscillator {
        Oscillator { duration: self.duration, omega0: self.omega0, zeta: self.zeta }
    }

    pub fn damping(&self) -> Damping {
        self.kernel().damping()
    }

    /// Displacement and velocity `t` seconds after starting from `(d0, v0)`, by the exact closed
    /// forms of section 5.2, before the rest predicate (see [`PhysicalSpring::lane_at`]).
    pub fn state(&self, d0: f64, v0: f64, t: f64) -> (f64, f64) {
        self.kernel().state(d0, v0, t)
    }

    /// The rest predicate of section 5.2, step 4, in every regime: `|d| <= 1e-4 span` and
    /// `|v| <= 1e-3 span / T`, or `e^(-zeta omega0 t) < 1e-5`.
    pub fn at_rest(&self, d: f64, v: f64, t: f64, span: f64) -> bool {
        self.kernel().at_rest(d, v, t, span)
    }

    /// When `e^(-zeta omega0 t)` falls below `1e-5`: at rest from then on, whatever the state.
    pub fn decay_time(&self) -> f64 {
        self.kernel().decay_time()
    }

    /// A lane starting `(d0, v0)` from its target, measured against `span`.
    ///
    /// Its `settle` is the earliest of the decay time and the time from which the envelopes of
    /// `|d|` and `|v|` stay within the predicate's bounds: from `settle` on, the predicate holds
    /// at every time. (It may hold earlier too; [`PhysicalSpring::lane_at`] shows the target
    /// whenever it does.) A pure function of the spring and its start: every frame rate and every
    /// seek agree on it.
    pub fn lane(&self, d0: f64, v0: f64, span: f64) -> SpringLane {
        self.kernel().lane(d0, v0, span)
    }

    /// The lane's displacement and velocity `t` seconds after it started: exactly `(0, 0)` wherever
    /// the rest predicate holds and from `settle` on (springs snap cleanly to exact targets).
    pub fn lane_at(&self, lane: &SpringLane, t: f64) -> (f64, f64) {
        self.kernel().lane_at(lane, t)
    }
}

/// `delta` moved by whole periods into `(-period / 2, period / 2]`: the shorter way round. A
/// period that isn't finite and positive leaves `delta` alone.
pub fn shortest_delta(delta: f64, period: f64) -> f64 {
    if !period.is_finite() || period <= 0.0 || !delta.is_finite() {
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

/// One node of a motion tree: a Dotwork layer, a pass, a Brushwork entity.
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::{SpringSample, SpringState};

    /// The sample `crate::core::PhysicalSpring::evaluate` gives where this spring's lane reads
    /// `(d, v)`: the target at rest, else `target + d` moving at `v`.
    fn sample(target: f64, (d, v): (f64, f64)) -> SpringSample {
        if (d, v) == (0.0, 0.0) {
            SpringSample { value: target, velocity: 0.0, settled: true }
        } else {
            SpringSample { value: target + d, velocity: v, settled: false }
        }
    }

    /// dotwork-core's `PhysicalSpring` and this one share one kernel: from the same start, core's
    /// `evaluate` is this spring's lane bit for bit, in every regime.
    #[test]
    fn core_and_eval_springs_move_the_same() {
        let regimes = [(1.0, -0.5), (0.8, -0.2), (0.6, 0.0), (0.5, 0.4), (1.2, 0.9)];
        let starts = [(1.0, 0.0, 0.0, 1.0), (2.5, -0.7, 1.0, 2.0), (-3.0, 4.0, 0.25, 10.0)];
        for (duration, bounce) in regimes {
            let eval_spring = PhysicalSpring::new(duration, bounce).expect("a valid spring");
            for (x0, v0, target, span) in starts {
                let from = SpringState { value: x0, velocity: v0 };
                let core_spring = crate::core::PhysicalSpring::new(from, target, duration, bounce, None, span);
                assert_eq!(core_spring.kernel(), eval_spring.kernel());
                assert_eq!(core_spring.physical_params(), (eval_spring.omega0, eval_spring.zeta));
                let lane = eval_spring.lane(x0 - target, v0, span);
                for i in 1..=300 {
                    let t = f64::from(i) * 0.01;
                    let want = sample(target, eval_spring.lane_at(&lane, t));
                    assert_eq!(core_spring.evaluate(t), want, "T {duration} b {bounce} x0 {x0} t {t}");
                }
            }
        }
    }

    /// Section 5.2's overdamped sample (T = 1, b = -0.5, a unit displacement from rest): at rest at
    /// 0.92 s through both surfaces, where `e^(-zeta omega0 t)` is about 9.5e-6, and still moving
    /// at 0.9 s.
    #[test]
    fn both_surfaces_rest_an_overdamped_spring_at_the_spec_bound() {
        let eval_spring = PhysicalSpring::new(1.0, -0.5).expect("a valid spring");
        let from = SpringState { value: 1.0, velocity: 0.0 };
        let core_spring = crate::core::PhysicalSpring::new(from, 0.0, 1.0, -0.5, None, 1.0);
        let lane = eval_spring.lane(1.0, 0.0, rest_span(Some(0.0), Some(1.0)));
        assert_eq!(eval_spring.lane_at(&lane, 0.92), (0.0, 0.0));
        assert_eq!(core_spring.evaluate(0.92), SpringSample { value: 0.0, velocity: 0.0, settled: true });
        let moving = eval_spring.lane_at(&lane, 0.9);
        assert!(moving.0 > 0.2, "{moving:?}");
        assert_eq!(core_spring.evaluate(0.9), sample(0.0, moving));
    }
}
