//! Section 5.2's physical spring and section 5.3's motion cascade, through the public API:
//! - the closed forms in each damping regime against their own derivative, and the exact rest
//!   predicate (`|d| <= 1e-4 span` and `|v| <= 1e-3 span / T`, or `e^(-zeta omega0 t) < 1e-5`) in
//!   every regime, including the overdamped sample the review measured (T = 1, b = -0.5, a unit
//!   displacement from rest at t = 0.92 is at rest: the decay is about 9.5e-6);
//! - an interruption: the spring re-aimed from its exact position and velocity at any moment goes
//!   on along the same curve, whatever the frame steps;
//! - the cascade: overrides, own slots, ancestors, defaults, an implicit cut when nothing is
//!   declared, and Brushwork phases and change families lowered as fluid motions that take their
//!   duration from up the climb;
//! - the shorter way round a wrapped value.

use dotwork_runtime::eval::{
    rest_span, shortest_delta, Damping, FluidField, MotionNode, MotionSpec, MotionTree, Phase, PhysicalSpring,
    TransitionSlots,
};
use dotwork_runtime::schema::NodeTransitionConfig;
use serde_json::json;

fn spring(duration: f64, bounce: f64) -> PhysicalSpring {
    PhysicalSpring::new(duration, bounce).expect("a valid spring")
}

#[test]
fn bounce_picks_the_damping() {
    let over = spring(1.0, -0.5);
    assert_eq!(over.damping(), Damping::Over);
    assert_eq!(over.zeta, 2.0);
    assert_eq!(over.omega0, 2.0 * std::f64::consts::PI);
    assert_eq!(spring(0.4, 0.0).damping(), Damping::Critical);
    let under = spring(0.4, 0.3);
    assert_eq!(under.damping(), Damping::Under);
    assert!((under.zeta - 0.7).abs() < 1e-15);
    // Out of range: no duration, a bounce at or below -1, above 0.95, or not a number.
    for (t, b) in [(0.0, 0.0), (-1.0, 0.0), (f64::NAN, 0.0), (1.0, -1.0), (1.0, 0.96), (1.0, f64::NAN)] {
        assert!(PhysicalSpring::new(t, b).is_none(), "{t} {b}");
    }
    assert!(MotionSpec::spring(1.0, 0.2, -0.1).is_none());
    assert_eq!(MotionSpec::spring(1.0, 0.2, 0.1), Some(MotionSpec::Spring { duration: 1.0, bounce: 0.2, delay: 0.1 }));
}

#[test]
fn each_closed_form_starts_where_it_is_told_and_its_velocity_is_its_slope() {
    for (t_dur, bounce) in [(1.0, -0.5), (0.6, 0.0), (0.5, 0.4), (2.0, 0.9)] {
        let s = spring(t_dur, bounce);
        for (d0, v0) in [(1.0, 0.0), (-0.3, 2.5), (0.0, -4.0)] {
            let (d, v) = s.state(d0, v0, 0.0);
            assert!((d - d0).abs() < 1e-12 && (v - v0).abs() < 1e-12, "{t_dur} {bounce}: ({d}, {v})");
            // A lane starts exactly where it is told.
            assert_eq!(s.lane_at(&s.lane(d0, v0, 1.0), 0.0), (d0, v0));
            for t in [0.01, 0.05, 0.13, 0.31] {
                let h = 1e-6;
                let (a, _) = s.state(d0, v0, t - h);
                let (b, _) = s.state(d0, v0, t + h);
                let (_, v) = s.state(d0, v0, t);
                let slope = (b - a) / (2.0 * h);
                assert!((slope - v).abs() < 1e-5 * (1.0 + v.abs()), "T {t_dur} b {bounce} ({d0}, {v0}) t {t}: {slope} vs {v}");
            }
        }
    }
}

#[test]
fn an_overdamped_spring_rests_once_it_has_decayed() {
    let s = spring(1.0, -0.5);
    // e^(-zeta omega0 t) < 1e-5 from ln(1e5) / (4 pi), about 0.9162 s.
    let decay = s.decay_time();
    assert!((decay - (1e5f64).ln() / (4.0 * std::f64::consts::PI)).abs() < 1e-12);
    assert!(decay < 0.92);
    let at = (-s.zeta * s.omega0 * 0.92).exp();
    assert!(at < 1e-5 && at > 9e-6, "{at}");

    let lane = s.lane(1.0, 0.0, rest_span(Some(0.0), Some(1.0)));
    assert!(lane.settle <= 0.92, "settle {}", lane.settle);
    // The sample the review measured: unsettled, the closed form still reads about
    // (0.228920, -0.385403) here; the rest predicate makes it the target exactly.
    let (d, v) = s.state(1.0, 0.0, 0.92);
    assert!((d - 0.228920).abs() < 2e-6 && (v + 0.385403).abs() < 2e-6, "({d}, {v})");
    assert_eq!(s.lane_at(&lane, 0.92), (0.0, 0.0));
    // Just before the decay bound it is still moving, and never snaps back later.
    let (d, _) = s.lane_at(&lane, 0.9);
    assert!(d > 0.2, "{d}");
    for t in [0.92, 1.0, 1.5, 3.0, 100.0] {
        assert_eq!(s.lane_at(&lane, t), (0.0, 0.0), "{t}");
    }
}

#[test]
fn the_rest_predicate_holds_in_every_regime() {
    for (t_dur, bounce) in [(1.0, -0.5), (0.8, -0.2), (0.6, 0.0), (0.5, 0.4), (1.2, 0.9)] {
        let s = spring(t_dur, bounce);
        let span = 2.0;
        let lane = s.lane(1.5, -0.7, span);
        assert!(lane.settle > 0.0 && lane.settle <= s.decay_time() + 1e-12, "T {t_dur} b {bounce}");
        // From `settle` on the predicate holds, so the lane shows the target exactly. (At `settle`
        // itself the lane snaps; the predicate is measured just after it, clear of rounding at the
        // bound.)
        assert_eq!(s.lane_at(&lane, lane.settle), (0.0, 0.0));
        let mut t = lane.settle + 1e-9;
        while t < lane.settle + 3.0 * t_dur {
            let (d, v) = s.state(1.5, -0.7, t);
            assert!(s.at_rest(d, v, t, span), "T {t_dur} b {bounce} t {t}: ({d}, {v})");
            assert_eq!(s.lane_at(&lane, t), (0.0, 0.0));
            t += 0.0137;
        }
        // Before it, the lane is the closed form unless the predicate already holds.
        for i in 1..20 {
            let t = lane.settle * f64::from(i) / 20.0;
            let (d, v) = s.state(1.5, -0.7, t);
            let want = if s.at_rest(d, v, t, span) { (0.0, 0.0) } else { (d, v) };
            assert_eq!(s.lane_at(&lane, t), want);
        }
    }
    // Already at rest: settled from the start.
    assert_eq!(spring(1.0, 0.2).lane(5e-5, 0.0, 1.0).settle, 0.0);
    assert_eq!(rest_span(Some(2.0), Some(2.0)), 1e-6);
    assert_eq!(rest_span(None, Some(2.0)), 1.0);
}

#[test]
fn an_interruption_carries_position_and_velocity_exactly() {
    for (t_dur, bounce) in [(1.0, -0.5), (0.6, 0.0), (0.5, 0.4)] {
        let s = spring(t_dur, bounce);
        let (d0, v0) = (1.0, 0.0);
        // Re-aimed at the same target at t1 from where it is, it goes on along the same curve.
        for t1 in [0.05, 0.1, 0.27] {
            let (d1, v1) = s.state(d0, v0, t1);
            for dt in [0.01, 0.1, 0.4] {
                let (a, va) = s.state(d0, v0, t1 + dt);
                let (b, vb) = s.state(d1, v1, dt);
                assert!((a - b).abs() < 1e-12 && (va - vb).abs() < 1e-10, "T {t_dur} b {bounce} t1 {t1} dt {dt}");
            }
            // Re-aimed at a new target 0.5 further on, its displacement moves by the jump and its
            // velocity carries on unchanged.
            let new = s.lane(d1 + 0.5, v1, 1.0);
            assert_eq!(s.lane_at(&new, 0.0), (d1 + 0.5, v1));
        }
    }
}

#[test]
fn the_cascade_resolves_nearest_first_and_cuts_when_nothing_is_declared() {
    let slow = MotionSpec::spring(1.2, 0.0, 0.0).unwrap();
    let quick = MotionSpec::spring(0.3, 0.2, 0.0).unwrap();
    let bouncy = MotionSpec::spring(0.5, 0.6, 0.1).unwrap();
    let mut tree = MotionTree {
        nodes: vec![
            MotionNode {
                id: "root".into(),
                parent: None,
                transitions: TransitionSlots { enter: quick.clone(), ..Default::default() },
                ..Default::default()
            },
            MotionNode { id: "child".into(), parent: Some(0), ..Default::default() },
        ],
        defaults: TransitionSlots { change: slow.clone(), ..Default::default() },
    };
    tree.nodes[1].state_overrides.insert("open".into(), TransitionSlots { exit: bouncy.clone(), ..Default::default() });
    let child = tree.index("child");
    // The override for the target, then the ancestor's own slot, then the defaults' phase, then
    // the defaults' change.
    assert_eq!(tree.resolve(child, "open", Phase::Exit), bouncy);
    assert_eq!(tree.resolve(child, "open", Phase::Enter), quick);
    assert_eq!(tree.resolve(child, "closed", Phase::Exit), slow);
    assert_eq!(tree.resolve(None, "open", Phase::Change), slow);
    // Nothing declared anywhere: an implicit cut, never Inherit.
    let empty = MotionTree::default();
    assert!(empty.is_empty());
    for phase in [Phase::Enter, Phase::Change, Phase::Exit] {
        assert_eq!(empty.resolve(None, "any", phase), MotionSpec::Cut);
    }
    // A parent loop ends the climb.
    let looped = MotionTree {
        nodes: vec![MotionNode { id: "a".into(), parent: Some(0), ..Default::default() }],
        defaults: TransitionSlots::default(),
    };
    assert_eq!(looped.resolve(Some(0), "x", Phase::Change), MotionSpec::Cut);
    assert_eq!(Phase::of(false, true), Phase::Enter);
    assert_eq!(Phase::of(true, false), Phase::Exit);
    assert_eq!(Phase::of(true, true), Phase::Change);
    assert_eq!(Phase::of(false, false), Phase::Change);
}

#[test]
fn brushwork_phases_lower_to_fluid_motions_that_inherit_a_duration() {
    let config: NodeTransitionConfig = serde_json::from_value(json!({
        "enter": {"kind": "wind", "windMode": "vortices", "delay": 0.2},
        "exit": {"kind": "cut"},
        "change": {"kind": "River", "values": {"speed": 2}}
    }))
    .expect("a Brushwork transition");
    let slots = TransitionSlots::from_brushwork(&config);
    assert_eq!(slots.exit, MotionSpec::Cut);
    let MotionSpec::Fluid { field: FluidField::Phase { kind, wind_mode }, duration: None, delay } = &slots.enter else {
        panic!("enter is a fluid phase: {:?}", slots.enter);
    };
    assert_eq!((kind.as_str(), wind_mode.as_ref().map(|w| w.as_str()), *delay), ("wind", Some("vortices"), 0.2));
    let MotionSpec::Fluid { field: FluidField::Change(change), duration: None, .. } = &slots.change else {
        panic!("change is a fluid family: {:?}", slots.change);
    };
    assert_eq!(change.kind, "River");

    // In a tree, a fluid motion with no duration takes the next one up the climb.
    let tree = MotionTree {
        nodes: vec![
            MotionNode {
                id: "page".into(),
                parent: None,
                transitions: TransitionSlots::all(MotionSpec::spring(0.9, 0.0, 0.0).unwrap()),
                ..Default::default()
            },
            MotionNode { id: "dot".into(), parent: Some(0), transitions: slots, ..Default::default() },
        ],
        defaults: TransitionSlots::default(),
    };
    let entered = tree.resolve(tree.index("dot"), "next", Phase::Enter);
    assert!(matches!(entered, MotionSpec::Fluid { duration: Some(d), .. } if d == 0.9), "{entered:?}");
    assert_eq!(entered.duration(), Some(0.9));
    assert_eq!(tree.resolve(tree.index("dot"), "next", Phase::Exit), MotionSpec::Cut);
    // A path motion keeps its own duration.
    let path = MotionSpec::Path { path_id: "swoop".into(), spread: 0.2, stagger: 0.05, duration: 1.4, delay: 0.0 };
    assert_eq!(path.duration(), Some(1.4));
}

#[test]
fn wrapped_values_take_the_shorter_way_round() {
    assert_eq!(shortest_delta(350.0, 360.0), -10.0);
    assert_eq!(shortest_delta(-350.0, 360.0), 10.0);
    assert_eq!(shortest_delta(180.0, 360.0), 180.0);
    assert_eq!(shortest_delta(-180.0, 360.0), 180.0);
    assert_eq!(shortest_delta(725.0, 360.0), 5.0);
    // No usable period, or no usable delta: as it is.
    assert_eq!(shortest_delta(350.0, 0.0), 350.0);
    assert_eq!(shortest_delta(350.0, f64::INFINITY), 350.0);
    assert_eq!(shortest_delta(350.0, f64::NAN), 350.0);
    assert!(shortest_delta(f64::NAN, 360.0).is_nan());
}
