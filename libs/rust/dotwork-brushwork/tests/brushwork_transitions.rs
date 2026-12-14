//! Live scene-transition preview knobs (`set_transition`): the default is the historic morph
//! byte for byte, scene endpoints never move, same-painting holds glide untouched, and the
//! opt-in routes are seeded, distinct, and respond to their knobs.

#![forbid(unsafe_code)]

use dotwork_brushwork::brushwork::{BrushworkEngine, TransitionMode, BRUSHWORK_INSTANCE_STRIDE_BYTES};
use serde_json::{json, Value};

const W: f64 = 960.0;
const H: f64 = 720.0;

fn painting(n: usize, salt: f64) -> Value {
    let xs: Vec<f64> = (0..n).map(|k| 10.0 + ((k as f64 * 37.0 + salt) % 80.0)).collect();
    let ys: Vec<f64> = (0..n).map(|k| 10.0 + ((k as f64 * 53.0 + salt * 3.0) % 80.0)).collect();
    json!({ "width": 100, "height": 100, "palette": ["#ffffff"], "x": xs, "y": ys })
}

/// `her` and `sky` keep one painting across both scenes (and move); `old` leaves, `new`
/// arrives, and `shape` swaps between two paintings.
fn book() -> Value {
    json!({
        "paintings": {
            "her": painting(24, 1.0), "sky": painting(24, 2.0),
            "old": painting(24, 3.0), "new": painting(24, 4.0),
            "round": painting(24, 5.0), "square": painting(24, 6.0)
        },
        "entities": {
            "her": { "forms": { "main": { "painting": "her" } } },
            "sky": { "forms": { "main": { "painting": "sky" } } },
            "old": { "forms": { "main": { "painting": "old" } } },
            "new": { "forms": { "main": { "painting": "new" } } },
            "shape": { "forms": { "main": { "painting": "round" }, "other": { "painting": "square" } } }
        },
        "scenes": [
            { "name": "a", "holds": {
                "sky": { "at": [0.0, -0.2], "size": 1.0 },
                "her": { "at": [-0.2, 0.1], "size": 0.5 },
                "old": { "at": [0.2, 0.0], "size": 0.4 },
                "shape": { "at": [0.0, 0.2], "size": 0.3 }
            } },
            { "name": "b", "holds": {
                "sky": { "at": [0.05, -0.25], "size": 1.0 },
                "her": { "at": [0.2, 0.05], "size": 0.6 },
                "new": { "at": [-0.2, 0.0], "size": 0.4 },
                "shape": { "as": "other", "at": [0.1, 0.2], "size": 0.3 }
            } }
        ]
    })
}

fn engine() -> BrushworkEngine {
    BrushworkEngine::from_book_value(&book(), 4096).expect("book loads")
}

fn frame(eng: &mut BrushworkEngine, story: f64, time: f64) -> Vec<u8> {
    eng.step(time, 1.0 / 60.0, W, H, None, Some(story), false);
    eng.instance_bytes().to_vec()
}

fn bytes_of(eng: &BrushworkEngine, id: &str) -> Vec<u8> {
    let idx = eng.entity_index_of(id).expect("entity") as u32;
    eng.entity_ranges()
        .iter()
        .find(|r| r.entity_index == idx)
        .map(|r| {
            let s = r.first as usize * BRUSHWORK_INSTANCE_STRIDE_BYTES;
            eng.instance_bytes()[s..s + r.count as usize * BRUSHWORK_INSTANCE_STRIDE_BYTES].to_vec()
        })
        .unwrap_or_default()
}

/// Heads (`px`, `py`) of an entity's latest instances.
fn heads(eng: &BrushworkEngine, id: &str) -> Vec<[f32; 2]> {
    bytes_of(eng, id)
        .chunks(BRUSHWORK_INSTANCE_STRIDE_BYTES)
        .map(|c| {
            let f = |o: usize| f32::from_le_bytes([c[o], c[o + 1], c[o + 2], c[o + 3]]);
            [f(8), f(12)]
        })
        .collect()
}

fn alphas(eng: &BrushworkEngine, id: &str) -> Vec<u8> {
    bytes_of(eng, id).chunks(BRUSHWORK_INSTANCE_STRIDE_BYTES).map(|c| c[27]).collect()
}

fn mean_dx(a: &[[f32; 2]], b: &[[f32; 2]]) -> f32 {
    a.iter().zip(b).map(|(p, q)| p[0] - q[0]).sum::<f32>() / a.len().max(1) as f32
}

fn spread(a: &[[f32; 2]], b: &[[f32; 2]]) -> f32 {
    a.iter().zip(b).map(|(p, q)| (p[0] - q[0]).hypot(p[1] - q[1])).sum::<f32>() / a.len().max(1) as f32
}

/// Steps a fresh engine (with `mode` set) through a short replay and returns every frame.
fn run(mode: Option<(&str, f64, f64, u32)>) -> Vec<Vec<u8>> {
    let mut eng = engine();
    if let Some((m, s, f, seed)) = mode {
        assert!(eng.set_transition(m, s, f, seed));
    }
    // The last frame repeats scene b at the same moment, so it is settled (no in-flight trail).
    [0.0, 0.1, 0.3, 0.5, 0.7, 0.9, 1.0, 1.0]
        .iter()
        .enumerate()
        .map(|(k, &sb)| frame(&mut eng, sb, k.min(6) as f64 * 0.25))
        .collect()
}

#[test]
fn default_and_explicit_original_are_byte_identical() {
    let plain = run(None);
    assert_eq!(plain, run(Some(("original", 1.0, 0.0, 0))));
    // The seed means nothing to the historic morph.
    assert_eq!(plain, run(Some(("original", 1.0, 0.0, 99))));
}

/// The six fluid winds of a book's `windMode` (`schema/book.rs`).
const FIELDS: [&str; 6] = ["starry", "vortices", "tide", "trade", "gather", "still"];

#[test]
fn endpoints_are_unchanged_in_every_mode() {
    let base = run(None);
    for mode in ["wind", "swirl", "loops", "dissolve"].into_iter().chain(FIELDS) {
        let got = run(Some((mode, 2.0, 1.0, 7)));
        assert_eq!(got[0], base[0], "{mode} at scene a");
        assert_eq!(got[7], base[7], "{mode} settled at scene b");
    }
}

#[test]
fn same_painting_holds_glide_untouched() {
    for mode in ["original", "wind", "swirl", "loops", "dissolve"].into_iter().chain(FIELDS) {
        for &sb in &[0.3, 0.5, 0.8] {
            let mut plain = engine();
            let mut eng = engine();
            assert!(eng.set_transition(mode, 2.0, 1.0, 3));
            frame(&mut plain, sb, 0.5);
            frame(&mut eng, sb, 0.5);
            for id in ["her", "sky"] {
                assert_eq!(bytes_of(&eng, id), bytes_of(&plain, id), "{mode} {id} @ {sb}");
            }
        }
    }
}

#[test]
fn routed_modes_differ_midway_from_each_other_and_from_original() {
    let mid = |m: &str| {
        let mut e = engine();
        assert!(e.set_transition(m, 1.0, 0.0, 11));
        frame(&mut e, 0.35, 1.0);
        (heads(&e, "old"), heads(&e, "shape"))
    };
    let modes = ["original", "wind", "swirl", "loops"];
    let all: Vec<_> = modes.iter().map(|m| mid(m)).collect();
    for i in 0..modes.len() {
        for j in i + 1..modes.len() {
            assert!(spread(&all[i].0, &all[j].0) > 2.0, "{} vs {} (old)", modes[i], modes[j]);
            assert!(spread(&all[i].1, &all[j].1) > 1.0, "{} vs {} (shape)", modes[i], modes[j]);
        }
    }
}

#[test]
fn outgoing_leaves_downstream_and_incoming_arrives_from_upstream() {
    let mut rest = engine();
    let mut wind = engine();
    assert!(wind.set_transition("wind", 1.0, 0.0, 5));
    frame(&mut rest, 0.4, 0.0);
    frame(&mut wind, 0.4, 0.0);
    let mut dis = engine();
    assert!(dis.set_transition("dissolve", 1.0, 0.0, 5));
    frame(&mut dis, 0.4, 0.0);
    assert!(mean_dx(&heads(&wind, "old"), &heads(&dis, "old")) > 5.0, "old blows downstream");
    assert!(mean_dx(&heads(&wind, "new"), &heads(&dis, "new")) < -5.0, "new comes from upstream");
}

#[test]
fn dissolve_is_a_pure_crossfade() {
    let mut eng = engine();
    assert!(eng.set_transition("dissolve", 2.0, 1.0, 1));
    frame(&mut eng, 0.4, 0.0);
    // Positions sit at the holds; alpha matches an undimmed crossfade.
    let mut a = engine();
    frame(&mut a, 0.0, 0.0);
    let at_rest = heads(&a, "old");
    let moved = heads(&eng, "old");
    let mut plain = engine();
    assert!(plain.set_transition("wind", 0.0, 0.0, 1));
    frame(&mut plain, 0.4, 0.0);
    assert_eq!(heads(&plain, "old"), moved, "zero-strength wind is no travel, like dissolve");
    assert_eq!(alphas(&plain, "old"), alphas(&eng, "old"), "dissolve ignores fade");
    assert_eq!(at_rest, moved);
}

#[test]
fn seed_changes_routes_and_is_deterministic() {
    let at = |seed: u32| {
        let mut e = engine();
        assert!(e.set_transition("swirl", 1.0, 0.45, seed));
        frame(&mut e, 0.3, 0.7);
        heads(&e, "old")
    };
    assert_eq!(at(4), at(4));
    assert!(spread(&at(4), &at(5)) > 0.5);
}

#[test]
fn strength_and_fade_knobs_scale_the_effect() {
    let probe = |s: f64, f: f64| {
        let mut e = engine();
        assert!(e.set_transition("loops", s, f, 2));
        frame(&mut e, 0.35, 0.0);
        (heads(&e, "old"), alphas(&e, "old").iter().map(|&a| a as u32).sum::<u32>())
    };
    let (rest, _) = probe(0.0, 0.0);
    let (weak, a0) = probe(0.5, 0.0);
    let (strong, a1) = probe(2.0, 1.0);
    assert!(spread(&strong, &rest) > spread(&weak, &rest) * 1.5);
    assert!(a1 < a0, "fade dims changing paint in flight");
    // Clamped: beyond-range knobs behave as their limits.
    let (over, a_over) = probe(9.0, 5.0);
    assert_eq!(over, strong);
    assert_eq!(a_over, a1);
}

#[test]
fn routes_ignore_the_scene_clock() {
    for mode in ["wind", "swirl", "loops"].into_iter().chain(FIELDS) {
        let at = |time: f64| {
            let mut e = engine();
            assert!(e.set_transition(mode, 1.0, 0.45, 3));
            frame(&mut e, 0.35, time);
            (heads(&e, "old"), heads(&e, "new"))
        };
        assert_eq!(at(0.0), at(37.5), "{mode} replays the same turn at any moment");
    }
}

#[test]
fn swirl_moves_neighbouring_points_continuously() {
    use dotwork_brushwork::brushwork::TransitionSettings;
    let tr = TransitionSettings::new(TransitionMode::Swirl, 2.0, 0.0, 17);
    let step = 1e-3_f32;
    for s in [-0.8_f32, -0.3, 0.4, 0.9] {
        let mut y = -0.5_f32;
        while y <= 0.5 {
            let mut x = -0.6_f32;
            while x <= 0.6 {
                let a = tr.offset(x, y, s, 0.5);
                let b = tr.offset(x + step, y, s, 0.5);
                let c = tr.offset(x, y + step, s, 0.5);
                let jump = (a[0] - b[0]).hypot(a[1] - b[1]).max((a[0] - c[0]).hypot(a[1] - c[1]));
                assert!(jump < 0.05, "swirl tears at ({x}, {y}) s={s}: {jump}");
                x += 0.013;
            }
            y += 0.017;
        }
    }
}

#[test]
fn huge_finite_knobs_clamp() {
    let mut e = engine();
    assert!(e.set_transition("wind", 1e300, -1e300, 1));
    assert_eq!(e.transition().strength, 2.0);
    assert_eq!(e.transition().fade, 0.0);
}

#[test]
fn malformed_settings_are_refused_and_change_nothing() {
    let mut eng = engine();
    assert!(eng.set_transition("wind", 1.5, 0.3, 8));
    let before = *eng.transition();
    assert!(!eng.set_transition("tornado", 1.0, 0.0, 0));
    assert!(!eng.set_transition("Wind", 1.0, 0.0, 0));
    assert!(!eng.set_transition("swirl", f64::NAN, 0.0, 0));
    assert!(!eng.set_transition("swirl", 1.0, f64::INFINITY, 0));
    assert_eq!(*eng.transition(), before);
    assert_eq!(eng.transition().mode, TransitionMode::Wind);
}

#[test]
fn replay_and_mode_changes_never_draw_stale_stretched_trails() {
    let mut eng = engine();
    assert!(eng.set_transition("wind", 2.0, 0.0, 1));
    for (k, sb) in [0.2, 0.4, 0.6].iter().enumerate() {
        frame(&mut eng, *sb, k as f64 * 0.1);
    }
    let tail_gap = |e: &BrushworkEngine, id: &str| {
        bytes_of(e, id)
            .chunks(BRUSHWORK_INSTANCE_STRIDE_BYTES)
            .map(|c| {
                let f = |o: usize| f32::from_le_bytes([c[o], c[o + 1], c[o + 2], c[o + 3]]);
                (f(8) - f(0)).hypot(f(12) - f(4))
            })
            .fold(0.0_f32, f32::max)
    };
    // Jump back (replay) — no trail spans the jump.
    frame(&mut eng, 0.1, 0.0);
    assert!(tail_gap(&eng, "new") < 12.0 && tail_gap(&eng, "shape") < 12.0);
    // Switch modes mid-flight — trails are forgotten.
    assert!(eng.set_transition("swirl", 2.0, 0.0, 1));
    frame(&mut eng, 0.1, 0.0);
    assert_eq!(tail_gap(&eng, "old"), 0.0);
    assert_eq!(tail_gap(&eng, "new"), 0.0);
    // Replaying the same settings is cheap and keeps the same frames.
    let a = run(Some(("loops", 1.0, 0.45, 9)));
    let b = run(Some(("loops", 1.0, 0.45, 9)));
    assert_eq!(a, b);
}

// ---- The six fluid winds (web `change.js` `apartWays`) ----

use dotwork_brushwork::brushwork::{TransitionSettings, WindField};

fn field(mode: &str, strength: f64, seed: u32) -> (TransitionSettings, WindField) {
    let tr = TransitionSettings::parse(mode, strength, 0.0, seed).expect("mode parses");
    assert!(tr.mode.is_field(), "{mode} is a fluid wind");
    let wind = WindField::for_settings(&tr);
    (tr, wind)
}

/// Scene points over (and a little beyond) a 4:3 page.
fn points() -> impl Iterator<Item = (f32, f32)> {
    (0..15).flat_map(|i| (0..11).map(move |j| (-0.75 + i as f32 * 0.107, -0.55 + j as f32 * 0.11)))
}

/// Stable dot bits for sample `k`.
fn bits(tr: &TransitionSettings, k: usize) -> u32 {
    tr.dot_bits(k, (k * 37 % 251) as u8)
}

#[test]
fn fluid_winds_parse_and_are_refused_when_misspelt() {
    for m in FIELDS {
        assert!(TransitionSettings::parse(m, 1.0, 0.0, 0).is_some_and(|t| t.mode.is_field()), "{m}");
    }
    for m in ["original", "wind", "swirl", "loops", "dissolve"] {
        assert!(!TransitionSettings::parse(m, 1.0, 0.0, 0).unwrap().mode.is_field(), "{m}");
    }
    let mut eng = engine();
    assert!(!eng.set_transition("Starry", 1.0, 0.0, 0));
    assert!(!eng.set_transition("vortex", 1.0, 0.0, 0));
    assert!(eng.set_transition("gather", 1.0, 0.0, 0));
    assert_eq!(eng.transition().mode, TransitionMode::Gather);
}

#[test]
fn fluid_winds_differ_midway_from_each_other_and_from_every_route() {
    let mid = |m: &str| {
        let mut e = engine();
        assert!(e.set_transition(m, 1.0, 0.0, 11));
        frame(&mut e, 0.35, 1.0);
        (heads(&e, "old"), heads(&e, "new"), heads(&e, "shape"))
    };
    let modes: Vec<&str> = ["original", "wind", "swirl", "loops"].into_iter().chain(FIELDS).collect();
    let all: Vec<_> = modes.iter().map(|m| mid(m)).collect();
    for i in 0..modes.len() {
        // The historic routes among themselves are compared by their own test.
        for j in (i + 1).max(4)..modes.len() {
            let (a, b) = (&all[i], &all[j]);
            assert!(spread(&a.0, &b.0) > 2.0, "{} vs {} (old)", modes[i], modes[j]);
            assert!(spread(&a.1, &b.1) > 2.0, "{} vs {} (new)", modes[i], modes[j]);
            assert!(spread(&a.2, &b.2) > 1.0, "{} vs {} (shape)", modes[i], modes[j]);
        }
    }
}

#[test]
fn fluid_winds_are_seeded_and_deterministic() {
    for mode in FIELDS {
        let at = |seed: u32| {
            let mut e = engine();
            assert!(e.set_transition(mode, 1.0, 0.45, seed));
            frame(&mut e, 0.4, 0.7);
            (heads(&e, "old"), heads(&e, "new"))
        };
        assert_eq!(at(4), at(4), "{mode} replays");
        let (a, b) = (at(4), at(5));
        assert!(spread(&a.0, &b.0) + spread(&a.1, &b.1) > 1.0, "{mode} seed moves its air");
    }
}

#[test]
fn fluid_winds_carry_old_downstream_and_bring_new_from_upstream() {
    for mode in ["trade", "vortices", "gather"] {
        let mut dis = engine();
        assert!(dis.set_transition("dissolve", 1.0, 0.0, 5));
        frame(&mut dis, 0.4, 0.0);
        let mut eng = engine();
        assert!(eng.set_transition(mode, 1.0, 0.0, 5));
        frame(&mut eng, 0.4, 0.0);
        assert!(mean_dx(&heads(&eng, "old"), &heads(&dis, "old")) > 5.0, "{mode}: old blows downstream");
        assert!(mean_dx(&heads(&eng, "new"), &heads(&dis, "new")) < -5.0, "{mode}: new comes from upstream");
    }
}

#[test]
fn rebaking_on_mode_or_seed_matches_a_fresh_engine() {
    let fresh = |m: &str, s: f64, f: f64, seed: u32| {
        let mut e = engine();
        assert!(e.set_transition(m, s, f, seed));
        frame(&mut e, 0.3, 0.0)
    };
    let mut eng = engine();
    assert!(eng.set_transition("starry", 1.0, 0.0, 3));
    frame(&mut eng, 0.3, 0.0);
    // Strength and fade alone reuse the baked air.
    assert!(eng.set_transition("starry", 1.6, 0.3, 3));
    assert_eq!(frame(&mut eng, 0.3, 0.0), fresh("starry", 1.6, 0.3, 3));
    // Through a historic route and another wind, then back with a new seed.
    assert!(eng.set_transition("swirl", 1.0, 0.0, 3));
    frame(&mut eng, 0.3, 0.0);
    assert!(eng.set_transition("vortices", 1.0, 0.0, 3));
    assert_eq!(frame(&mut eng, 0.3, 0.0), fresh("vortices", 1.0, 0.0, 3));
    assert!(eng.set_transition("starry", 1.0, 0.0, 4));
    assert_eq!(frame(&mut eng, 0.3, 0.0), fresh("starry", 1.0, 0.0, 4));
}

#[test]
fn fluid_routes_rest_at_both_ends_and_finish_before_the_turn_does() {
    for mode in FIELDS {
        let (tr, wind) = field(mode, 2.0, 9);
        let mut moved = 0.0_f32;
        let mut n = 0.0_f32;
        for (k, (x, y)) in points().enumerate() {
            let b = bits(&tr, k);
            let local = [x * 0.5, y * 0.5];
            assert_eq!(wind.offset(&tr, x, y, local, 0.0, b), [0.0, 0.0], "{mode} at rest");
            // 1e-6 is past zero, so the route has technically begun; a point whose
            // start is 0 moves by a vanishing amount (~1e-11), never exactly 0.
            let early = wind.offset(&tr, x, y, local, 1e-6, b);
            assert!(early[0].hypot(early[1]) < 1e-8, "{mode} has barely set out: {early:?}");
            for s in [1.0_f32, -1.0] {
                let end = wind.offset(&tr, x, y, local, s, b);
                assert_eq!(wind.offset(&tr, x, y, local, s * 0.9, b), end, "{mode} landed by 0.9 ({s})");
                moved += end[0].hypot(end[1]);
                n += 1.0;
            }
        }
        assert!(moved / n > 0.15, "{mode} travels: {}", moved / n);
        // An unbaked field (or one baked for other settings) never moves paint.
        let other = TransitionSettings::parse(mode, 2.0, 0.0, 10).unwrap();
        assert_eq!(wind.offset(&other, 0.1, 0.1, [0.0; 2], 0.5, 1), [0.0, 0.0]);
        assert_eq!(WindField::new().offset(&tr, 0.1, 0.1, [0.0; 2], 0.5, 1), [0.0, 0.0]);
        // Zero strength is no travel.
        let (calm, calm_wind) = field(mode, 0.0, 9);
        assert_eq!(calm_wind.offset(&calm, 0.1, 0.1, [0.0; 2], 0.5, 1), [0.0, 0.0]);
    }
}

#[test]
fn fluid_routes_move_neighbours_together_and_never_tear() {
    // Including across `gather`'s flock edges and the grid's own cells and edges.
    let step = 1e-3_f32;
    for mode in FIELDS {
        let (tr, wind) = field(mode, 2.0, 17);
        for s in [-1.0_f32, -0.6, -0.25, 0.2, 0.5, 1.0] {
            let mut y = -0.8_f32;
            while y <= 0.8 {
                let mut x = -1.0_f32;
                while x <= 1.0 {
                    let o = |x: f32, y: f32| wind.offset(&tr, x, y, [0.1, -0.1], s, 12345);
                    let (a, b, c) = (o(x, y), o(x + step, y), o(x, y + step));
                    let jump = (a[0] - b[0]).hypot(a[1] - b[1]).max((a[0] - c[0]).hypot(a[1] - c[1]));
                    assert!(jump < 0.02, "{mode} tears at ({x}, {y}) s={s}: {jump}");
                    x += 0.0137;
                }
                y += 0.0113;
            }
        }
    }
}

#[test]
fn fluid_routes_are_smooth_through_the_turn() {
    for mode in FIELDS {
        let (tr, wind) = field(mode, 2.0, 21);
        for (k, (x, y)) in points().enumerate().step_by(7) {
            let b = bits(&tr, k);
            for sign in [1.0_f32, -1.0] {
                let mut last = [0.0_f32; 2];
                let mut worst = 0.0_f32;
                for n in 1..=1000 {
                    let o = wind.offset(&tr, x, y, [0.0, 0.0], sign * n as f32 / 1000.0, b);
                    worst = worst.max((o[0] - last[0]).hypot(o[1] - last[1]));
                    last = o;
                }
                assert!(worst < 0.02, "{mode} jumps at ({x}, {y}) {sign}: {worst}");
            }
        }
    }
}

/// Mean full-route displacement over the picked page points, and mean `|route|`.
fn full_routes(mode: &str, s: f32, pick: impl Fn(f32, f32) -> bool) -> ([f32; 2], f32) {
    let (tr, wind) = field(mode, 1.0, 7);
    let (mut sum, mut len, mut n) = ([0.0_f32; 2], 0.0_f32, 0.0_f32);
    for (k, (x, y)) in points().enumerate().filter(|(_, (x, y))| pick(*x, *y)) {
        let o = wind.offset(&tr, x, y, [0.0, 0.0], s, bits(&tr, k));
        sum[0] += o[0];
        sum[1] += o[1];
        len += o[0].hypot(o[1]);
        n += 1.0;
    }
    ([sum[0] / n, sum[1] / n], len / n)
}

/// Mean total turning (radians) of the leaving routes over the page's points.
fn winding(mode: &str) -> f32 {
    use std::f32::consts::{PI, TAU};
    let (tr, wind) = field(mode, 1.0, 7);
    let mut total = 0.0_f32;
    let mut n = 0.0_f32;
    for (x, y) in points() {
        let way: Vec<[f32; 2]> =
            (0..=200).map(|k| wind.offset(&tr, x, y, [0.0, 0.0], k as f32 / 200.0, 1)).collect();
        let mut heading: Option<f32> = None;
        for w in way.windows(2) {
            let (dx, dy) = (w[1][0] - w[0][0], w[1][1] - w[0][1]);
            if dx.hypot(dy) < 1e-5 {
                continue;
            }
            let h = dy.atan2(dx);
            if let Some(p) = heading {
                let d = (h - p + PI).rem_euclid(TAU) - PI;
                total += d.abs();
            }
            heading = Some(h);
        }
        n += 1.0;
    }
    total / n
}

#[test]
fn each_fluid_wind_keeps_its_own_character() {
    let all = |_: f32, _: f32| true;
    let (starry, starry_len) = full_routes("starry", 1.0, all);
    let (trade, _) = full_routes("trade", 1.0, all);
    let (tide, _) = full_routes("tide", 1.0, all);
    let (_, still_len) = full_routes("still", 1.0, all);
    let (v, g, t, s) = (winding("vortices"), winding("gather"), winding("trade"), winding("still"));
    // tide: buoyant mist lifts (up is -y), and lifts faster in the upper air than below.
    assert!(tide[1] < -0.2 && -tide[1] > tide[0].abs(), "tide lifts: {tide:?}");
    let (upper, _) = full_routes("tide", 1.0, |_, y| y < -0.25);
    let (lower, _) = full_routes("tide", 1.0, |_, y| y > 0.25);
    assert!(upper[1] < lower[1] - 0.05, "upper mist lifts faster: {upper:?} vs {lower:?}");

    // trade: the strongest downstream push, and one gust front: the upstream side has set out
    // further than the downstream side partway through.
    assert!(trade[0] > 0.3 && trade[0] > starry[0] + 0.1, "trade blows downstream: {trade:?} vs {starry:?}");
    let (_, left) = full_routes("trade", 0.3, |x, _| x < -0.35);
    let (_, right) = full_routes("trade", 0.3, |x, _| x > 0.35);
    assert!(left > right * 1.3, "trade peels from upstream: {left} vs {right}");

    // still: slower and shorter than the starry breeze it shares a shape with.
    assert!(still_len < starry_len * 0.8, "still drifts less: {still_len} vs {starry_len}");

    // vortices and gather wind and swoop; trade and still run comparatively straight.
    assert!(v > t * 1.3 && v > s * 1.3, "vortices spiral: {v} vs trade {t}, still {s}");
    // No rule ranks gather above trade (trade has its own rolling wake); gather
    // only has to bend substantially more than still's oil drift.
    assert!(g > s * 1.3, "gather swoops: {g} vs still {s}");
}

#[test]
fn still_rides_broader_eddies_than_starry() {
    // Mean change of the full route between points one grid cell apart: broad eddies vary slowly.
    let roughness = |mode: &str| {
        let (tr, wind) = field(mode, 1.0, 7);
        let mut sum = 0.0_f32;
        let mut n = 0.0_f32;
        for (x, y) in points() {
            let a = wind.offset(&tr, x, y, [0.0, 0.0], 1.0, 1);
            let b = wind.offset(&tr, x + 0.08, y, [0.0, 0.0], 1.0, 1);
            let c = wind.offset(&tr, x, y + 0.08, [0.0, 0.0], 1.0, 1);
            sum += (a[0] - b[0]).hypot(a[1] - b[1]) + (a[0] - c[0]).hypot(a[1] - c[1]);
            n += 2.0;
        }
        sum / n
    };
    let (still, starry) = (roughness("still"), roughness("starry"));
    assert!(still < starry * 0.75, "still {still} vs starry {starry}");
}

// ---- Fluid winds: each dot's ink follows its own flight, not the layer crossfade ----

/// `(heads, alphas)` of `id` after one frame of a fresh `mode` engine at `story` (fade 0). A
/// row the engine skips as wholly transparent comes back empty.
fn flown(mode: &str, story: f64, id: &str) -> (Vec<[f32; 2]>, Vec<u8>) {
    let mut e = engine();
    assert!(e.set_transition(mode, 1.0, 0.0, 13));
    frame(&mut e, story, 0.5);
    (heads(&e, id), alphas(&e, id))
}

#[test]
fn fluid_winds_cross_leaving_and_arriving_paint_with_per_dot_ink() {
    for mode in FIELDS {
        // Mid-turn (story 0.5): old and new are both lit at once, and
        // within each dots sit at different points of their staggered flights, so ink is not
        // one layer value.
        for id in ["old", "new"] {
            let (_, a) = flown(mode, 0.5, id);
            assert!(a.iter().any(|&v| v > 0), "{mode} {id} is lit mid-turn");
            let (lo, hi) = (a.iter().min().copied().unwrap_or(0), a.iter().max().copied().unwrap_or(0));
            let mut distinct = a.clone();
            distinct.sort_unstable();
            distinct.dedup();
            assert!(hi - lo > 64 && distinct.len() >= 3, "{mode} {id} alphas spread: {a:?}");
        }
    }
}

#[test]
fn fluid_winds_hide_parked_dots_and_keep_home_dots_full() {
    // `(id, story where its whole way is done, story where it has not set out)`: every dot has
    // landed by arc 0.9 (see `fluid_routes_rest_at_both_ends_...`), so arc 0.95 is the far end.
    let sides = [("old", 0.95, 0.0), ("new", 0.05, 1.0)];
    let mut parked_mid = 0;
    let mut home_mid = 0;
    for mode in FIELDS {
        for (id, far, rest) in sides {
            let (home, home_a) = flown(mode, rest, id);
            assert!(home_a.iter().all(|&v| v > 0), "{mode} {id} rests fully lit");
            // Far away, even with fade 0, nothing shows (an absent row is transparent too).
            let (away, away_a) = flown(mode, far, id);
            assert!(away_a.iter().all(|&v| v == 0), "{mode} {id} parked far is invisible: {away_a:?}");
            // Interior of the turn: a dot already on its far plateau (same displaced head as at
            // the far end) is invisible; a dot not yet set out (head at home) has its full
            // resting ink. Departures are staggered and every dot has set out before arc 0.5, so
            // no single sample holds both kinds — check the same rules on several interior
            // samples and require both kinds across them.
            if away.len() != home.len() {
                continue;
            }
            for story in [0.35, 0.5, 0.65] {
                let (mid, mid_a) = flown(mode, story, id);
                if mid.len() != home.len() {
                    continue;
                }
                for k in 0..mid.len() {
                    if mid[k] == away[k] && away[k] != home[k] {
                        assert_eq!(mid_a[k], 0, "{mode} {id} dot {k} parked at story {story}");
                        parked_mid += 1;
                    } else if mid[k] == home[k] {
                        assert_eq!(mid_a[k], home_a[k], "{mode} {id} dot {k} at home is full at story {story}");
                        home_mid += 1;
                    }
                }
            }
        }
    }
    assert!(
        parked_mid > 0 && home_mid > 0,
        "interior samples have parked ({parked_mid}) and home ({home_mid}) dots"
    );
}

#[test]
fn fluid_wind_ink_is_the_same_after_reversal_or_seek() {
    for mode in FIELDS {
        let fresh = (flown(mode, 0.5, "old").1, flown(mode, 0.5, "new").1);
        let mut e = engine();
        assert!(e.set_transition(mode, 1.0, 0.0, 13));
        // Play forward past the middle, reverse back to it, then seek away and back.
        for (k, sb) in [0.1, 0.3, 0.7, 0.9, 0.5].iter().enumerate() {
            frame(&mut e, *sb, k as f64 * 0.1);
        }
        assert_eq!((alphas(&e, "old"), alphas(&e, "new")), fresh, "{mode} reversed");
        frame(&mut e, 0.02, 3.0);
        frame(&mut e, 0.5, 3.1);
        assert_eq!((alphas(&e, "old"), alphas(&e, "new")), fresh, "{mode} seeked");
    }
}

// ---- Moving dabs point along their on-screen trajectory (Boat → Seagull, trade winds) ----

/// `(tail, head, radius)` of one instance.
type Stroke = ([f32; 2], [f32; 2], f32);

/// `(tail, head, radius)` of an entity's latest instances.
fn strokes(eng: &BrushworkEngine, id: &str) -> Vec<Stroke> {
    bytes_of(eng, id)
        .chunks(BRUSHWORK_INSTANCE_STRIDE_BYTES)
        .map(|c| {
            let f = |o: usize| f32::from_le_bytes([c[o], c[o + 1], c[o + 2], c[o + 3]]);
            ([f(0), f(4)], [f(8), f(12)], f(16))
        })
        .collect()
}

/// Plays `steps` of `(story, time)` and checks each fast-moving dab of `old`/`new` points along
/// its frame-to-frame head delta. Returns `(aligned, fast)` per entity.
fn trajectory_alignment(steps: &[(f64, f64)]) -> [(usize, usize); 2] {
    let mut b = book();
    // The outgoing entity also streams left along a full-width guide while it is routed off.
    b["entities"]["old"]["forms"]["main"]["arrows"] =
        json!([{ "path": [[-0.5, 0.0], [0.5, 0.0]], "speed": -0.15 }]);
    let mut eng = BrushworkEngine::from_book_value(&b, 4096).expect("book loads");
    assert!(eng.set_transition("trade", 2.0, 0.0, 7));
    let ids = ["old", "new"];
    let mut prev: [Vec<Stroke>; 2] = Default::default();
    let mut out = [(0, 0); 2];
    let mut prev_time: Option<f64> = None;
    for &(story, time) in steps {
        // A clock that has not moved since the last step is paused: dt = 0.
        let dt = if prev_time == Some(time) { 0.0 } else { 1.0 / 60.0 };
        eng.step(time, dt, W, H, None, Some(story), false);
        prev_time = Some(time);
        for (k, id) in ids.iter().enumerate() {
            let now = strokes(&eng, id);
            if now.len() == prev[k].len() {
                for (&(tail, head, r), &(_, was, _)) in now.iter().zip(&prev[k]) {
                    let len = (head[0] - tail[0]).hypot(head[1] - tail[1]);
                    assert!(len <= 5.0 * r.max(1.0) + 1e-3, "{id} stroke {len} > 5·r ({r})");
                    let d = [head[0] - was[0], head[1] - was[1]];
                    let dl = d[0].hypot(d[1]);
                    // Skip slow dabs and wrap / replay jumps.
                    if dl <= 1.5 || dl > 8.0 * r.max(4.0) {
                        continue;
                    }
                    if dl > r {
                        assert!(len > 0.0, "{id} moves {dl} px but draws a zero-length dab");
                    }
                    out[k].1 += 1;
                    if len > 1e-3 {
                        let cos = (d[0] * (head[0] - tail[0]) + d[1] * (head[1] - tail[1])) / (dl * len);
                        out[k].0 += (cos > 0.9) as usize;
                    }
                }
            }
            prev[k] = now;
        }
    }
    out
}

fn assert_aligned(label: &str, got: [(usize, usize); 2]) {
    let [(oa, of), (na, nf)] = got;
    assert!(of > 20, "{label}: outgoing has fast routed dabs ({of})");
    assert!(oa as f32 >= 0.95 * of as f32, "{label}: outgoing aligned {oa}/{of}");
    assert!(nf > 20, "{label}: incoming has fast routed dabs ({nf})");
    assert!(na as f32 >= 0.95 * nf as f32, "{label}: incoming aligned {na}/{nf}");
}

#[test]
fn moving_dabs_point_along_their_trajectory_both_ways() {
    // ~9 s turn at 60 Hz: small, smooth storyboard steps with a running clock.
    let n = 540;
    let fwd: Vec<(f64, f64)> = (0..=n).map(|k| (k as f64 / n as f64, k as f64 / 60.0)).collect();
    assert_aligned("forward", trajectory_alignment(&fwd));
    let back: Vec<(f64, f64)> = (0..=n).map(|k| (1.0 - k as f64 / n as f64, k as f64 / 60.0)).collect();
    assert_aligned("reverse", trajectory_alignment(&back));
}

#[test]
fn paused_clock_with_scene_progress_still_points_along_travel() {
    let n = 540;
    let paused: Vec<(f64, f64)> = (0..=n).map(|k| (k as f64 / n as f64, 2.0)).collect();
    assert_aligned("paused", trajectory_alignment(&paused));
}

/// Plays a trade-wind turn at `hz` modelled on the Boat leaving: the outgoing entity streams
/// along a full-width positive guide (Boat wave speed) whose wrap seam sits off screen left at
/// rest, while the trade wind carries it RIGHT so the seam drifts into view. A dense row of
/// dabs near the guide's leading edge ensures many crossings. Returns
/// `(on-screen wraps, worst alpha at one)`.
fn seam_wraps(hz: f64) -> (usize, u8) {
    let mut b = book();
    let xs: Vec<f64> = (0..256).map(|k| 60.0 + 39.9 * k as f64 / 255.0).collect();
    let ys = vec![50.0; xs.len()];
    b["paintings"]["old"] =
        json!({ "width": 100, "height": 100, "palette": ["#ffffff"], "x": xs, "y": ys });
    b["entities"]["old"]["forms"]["main"]["arrows"] =
        json!([{ "path": [[-0.5, 0.0], [0.5, 0.0]], "speed": 0.042596 }]);
    b["scenes"][0]["holds"]["old"] = json!({ "at": [0.0, 0.0], "size": 1.3 });
    let mut eng = BrushworkEngine::from_book_value(&b, 4096).expect("book loads");
    assert!(eng.set_transition("trade", 1.0, 0.4, 25317));
    let n = (9.0 * hz) as usize;
    let mut prev: Vec<[f32; 2]> = Vec::new();
    let (mut wraps, mut worst) = (0usize, 0u8);
    for k in 0..=n {
        eng.step(k as f64 / hz, 1.0 / hz, W, H, None, Some(k as f64 / n as f64), false);
        let (now, alpha) = (heads(&eng, "old"), alphas(&eng, "old"));
        if now.len() == prev.len() {
            for ((p, was), &a) in now.iter().zip(&prev).zip(&alpha) {
                // A wrap: the head jumps most of the painting's width in one step.
                let on_screen = (0.0..W as f32).contains(&p[0]) && (0.0..H as f32).contains(&p[1]);
                if (p[0] - was[0]).abs() > 0.4 * 960.0 * 1.3 && on_screen {
                    wraps += 1;
                    worst = worst.max(a);
                }
            }
        }
        prev = now;
    }
    (wraps, worst)
}

#[test]
fn wind_carried_guide_seam_never_pops_dots_into_view() {
    for hz in [60.0, 30.0] {
        let (wraps, worst) = seam_wraps(hz);
        assert!(wraps > 0, "{hz} Hz: the wind carries the guide's seam into view");
        assert!(worst < 10, "{hz} Hz: a dot wraps into view at alpha {worst}");
    }
}

// ---- Direct scene swaps (`step_between`): any scene straight to any other, e.g. Boat → Galaxy ----

use allocation_counter::measure;

/// Boat → Harbour → Galaxy. `sky` is held in all three but sits somewhere else (and smaller) in
/// the harbour; `nebula` lives only in the harbour. `old` and `leaf` leave the boat; `spark` and
/// `comet` (an `of` alias of `star`) arrive in the galaxy. `old` exits and `comet` enters on
/// their own phase timing; `leaf` and `spark` follow the book's change. The galaxy's change is
/// the named preset `drift` (loops, 4.2 s); the book's default change is `breeze` (swirl, 1.5 s).
fn voyage() -> Value {
    json!({
        "paintings": {
            "sky": painting(24, 2.0), "old": painting(24, 3.0), "leaf": painting(24, 7.0),
            "nebula": painting(24, 8.0), "spark": painting(24, 9.0), "star": painting(24, 4.0)
        },
        "change": "breeze",
        "changes": {
            "breeze": { "river": "swirl", "duration": 1.5 },
            "drift": { "river": "loops", "duration": 4.2 }
        },
        "entities": {
            "sky": { "forms": { "main": { "painting": "sky" } } },
            "old": {
                "forms": { "main": { "painting": "old" } },
                "transition": { "exit": { "kind": "fade", "delay": 1.0, "duration": 1.0 } }
            },
            "leaf": { "forms": { "main": { "painting": "leaf" } } },
            "nebula": { "forms": { "main": { "painting": "nebula" } } },
            "spark": { "forms": { "main": { "painting": "spark" } } },
            "star": { "forms": { "main": { "painting": "star" } } }
        },
        "scenes": [
            { "name": "boat", "holds": {
                "sky": { "at": [0.0, -0.2], "size": 1.0 },
                "old": { "at": [0.2, 0.0], "size": 0.4 },
                "leaf": { "at": [-0.25, 0.15], "size": 0.35 }
            } },
            { "name": "harbour", "holds": {
                "sky": { "at": [0.4, 0.3], "size": 0.5 },
                "nebula": { "at": [-0.3, -0.25], "size": 0.45 }
            } },
            { "name": "galaxy", "change": "drift", "holds": {
                "sky": { "at": [0.0, 0.2], "size": 1.0 },
                "spark": { "at": [0.25, -0.15], "size": 0.3 },
                "comet": {
                    "of": "star", "at": [-0.1, 0.0], "size": 0.38,
                    "transition": { "enter": { "kind": "fade", "delay": 2.0, "duration": 1.0 } }
                }
            } }
        ]
    })
}

/// A voyage engine on the explicit historic morph (tests opt into `paperclip` themselves).
fn voyage_engine(book: &Value) -> BrushworkEngine {
    let mut eng = BrushworkEngine::from_book_value(book, 4096).expect("voyage loads");
    assert!(eng.set_transition("original", 1.0, 0.0, 0));
    eng
}

/// The voyage with only the named scenes, in that order (same cast, so same entity indices).
fn voyage_of(names: &[&str]) -> Value {
    let mut b = voyage();
    let scenes = b["scenes"].as_array().expect("scenes").clone();
    b["scenes"] = Value::Array(
        names
            .iter()
            .map(|n| scenes.iter().find(|s| s["name"] == *n).expect("scene").clone())
            .collect(),
    );
    b
}

/// The voyage with no book or scene `change` at all.
fn voyage_unchanged() -> Value {
    let mut b = voyage();
    b.as_object_mut().expect("book").remove("change");
    b.as_object_mut().expect("book").remove("changes");
    b["scenes"][2].as_object_mut().expect("galaxy").remove("change");
    b
}

fn between(eng: &mut BrushworkEngine, from: usize, to: usize, progress: f64) -> Vec<u8> {
    eng.step_between(0.5, 1.0 / 60.0, W, H, from, to, progress, false);
    eng.instance_bytes().to_vec()
}

fn alpha_sum(eng: &BrushworkEngine, id: &str) -> u32 {
    alphas(eng, id).iter().map(|&a| a as u32).sum()
}

const BOAT: usize = 0;
const HARBOUR: usize = 1;
const GALAXY: usize = 2;

#[test]
fn paperclip_mode_is_accepted() {
    let mut eng = voyage_engine(&voyage());
    assert!(eng.set_transition("paperclip", 1.0, 0.0, 3));
    assert!(!eng.set_transition("Paperclip", 1.0, 0.0, 3));
}

#[test]
fn step_between_returns_the_same_summary_as_step() {
    let mut a = voyage_engine(&voyage());
    let mut b = voyage_engine(&voyage());
    let direct = a.step_between(0.5, 1.0 / 60.0, W, H, BOAT, HARBOUR, 0.5, false);
    let story = b.step(0.5, 1.0 / 60.0, W, H, None, Some(0.25), false);
    assert_eq!(direct.instance_count, story.instance_count);
    assert_eq!(a.instance_bytes(), b.instance_bytes());
}

#[test]
fn adjacent_step_between_matches_the_storyboard() {
    for p in [0.0, 0.25, 0.75, 1.0] {
        let mut a = voyage_engine(&voyage());
        let mut b = voyage_engine(&voyage());
        assert_eq!(between(&mut a, BOAT, HARBOUR, p), frame(&mut b, p * 0.5, 0.5), "boat→harbour @ {p}");
        let mut a = voyage_engine(&voyage());
        let mut b = voyage_engine(&voyage());
        assert_eq!(
            between(&mut a, HARBOUR, GALAXY, p),
            frame(&mut b, 0.5 + p * 0.5, 0.5),
            "harbour→galaxy @ {p}"
        );
    }
}

#[test]
fn direct_boat_to_galaxy_skips_the_harbour_both_ways() {
    for p in [0.0, 0.2, 0.5, 0.8, 1.0] {
        // Forward: exactly a book whose only scenes are boat then galaxy.
        let mut direct = voyage_engine(&voyage());
        let mut pair = voyage_engine(&voyage_of(&["boat", "galaxy"]));
        assert_eq!(between(&mut direct, BOAT, GALAXY, p), frame(&mut pair, p, 0.5), "boat→galaxy @ {p}");
        assert_eq!(alpha_sum(&direct, "nebula"), 0, "boat→galaxy @ {p}: the harbour's nebula never shows");
        assert_eq!(heads(&direct, "sky"), heads(&pair, "sky"), "boat→galaxy @ {p}: sky never visits the harbour");
        // Backward: exactly a book whose only scenes are galaxy then boat.
        let mut direct = voyage_engine(&voyage());
        let mut pair = voyage_engine(&voyage_of(&["galaxy", "boat"]));
        assert_eq!(between(&mut direct, GALAXY, BOAT, p), frame(&mut pair, p, 0.5), "galaxy→boat @ {p}");
        assert_eq!(alpha_sum(&direct, "nebula"), 0, "galaxy→boat @ {p}: the harbour's nebula never shows");
    }
    // Endpoints are the settled scenes themselves.
    let mut direct = voyage_engine(&voyage());
    let mut story = voyage_engine(&voyage());
    assert_eq!(between(&mut direct, BOAT, GALAXY, 0.0), frame(&mut story, 0.0, 0.5));
    let mut direct = voyage_engine(&voyage());
    let mut story = voyage_engine(&voyage());
    assert_eq!(between(&mut direct, BOAT, GALAXY, 1.0), frame(&mut story, 1.0, 0.5));
}

#[test]
fn the_storyboard_still_passes_through_the_harbour() {
    let mut story = voyage_engine(&voyage());
    frame(&mut story, 0.5, 0.5);
    assert!(alpha_sum(&story, "nebula") > 0, "the storyboard shows the harbour's nebula");
    for (from, to) in [(BOAT, GALAXY), (GALAXY, BOAT)] {
        let mut direct = voyage_engine(&voyage());
        between(&mut direct, from, to, 0.5);
        let gap = spread(&heads(&direct, "sky"), &heads(&story, "sky"));
        assert!(gap > 20.0, "{from}→{to}: direct sky skips the harbour's placement ({gap} px)");
    }
}

#[test]
fn transition_duration_follows_the_destination_change_preset() {
    // Durations are stored as f32 and promoted to f64, so 4.2 is only close, not exact.
    let close = |got: f64, want: f64, why: &str| assert!((got - want).abs() < 1e-6, "{why}: {got} vs {want}");
    let eng = voyage_engine(&voyage());
    close(eng.transition_duration(BOAT, GALAXY), 4.2, "galaxy says `drift`");
    close(eng.transition_duration(HARBOUR, GALAXY), 4.2, "galaxy says `drift`");
    // `old` has only an exit rule and `comet` only an enter rule, so neither stretches this turn.
    close(eng.transition_duration(GALAXY, BOAT), 1.5, "boat inherits the book's `breeze`");
    // Harbour inherits `breeze` (1.5 s), but `old` leaves the boat with a 1 s delay + 1 s fade,
    // and a turn always lasts long enough for every phase to finish: 2.0 s.
    close(eng.transition_duration(BOAT, HARBOUR), 2.0, "old's exit (1 s delay + 1 s) outlasts `breeze`");
    let d = voyage_engine(&voyage_unchanged()).transition_duration(BOAT, GALAXY);
    assert!(d.is_finite() && d > 0.0, "a book without changes still has a usable duration ({d})");
}

#[test]
fn named_scene_id_goes_straight_from_boat_to_galaxy() {
    // A fresh engine on an authored book: no `set_transition`, the Paperclip styles apply.
    let mut eng = BrushworkEngine::from_book_value(&voyage(), 4096).expect("voyage loads");
    let dt = 1.0 / 60.0;
    // Settle on the boat first.
    eng.step(0.0, dt, W, H, Some("boat"), None, false);
    let full = alpha_sum(&eng, "old");
    assert!(full > 0, "starts on the boat");
    // `drift` lasts 4.2 s; 6 s of frames is ample to arrive.
    for f in 1..=360 {
        eng.step(f as f64 * dt, dt, W, H, Some("galaxy"), None, false);
        assert_eq!(alpha_sum(&eng, "nebula"), 0, "frame {f}: the harbour's nebula never shows");
        if f <= 30 {
            // `old` exits after its authored 1 s delay, so the first 0.5 s it stays full.
            assert_eq!(alpha_sum(&eng, "old"), full, "frame {f}: `old` waits out its authored delay");
        }
    }
    let mut galaxy = voyage_engine(&voyage());
    frame(&mut galaxy, 1.0, 6.0);
    assert_eq!(alpha_sum(&eng, "old"), 0, "the boat's `old` has left");
    assert_eq!(alpha_sum(&eng, "spark"), alpha_sum(&galaxy, "spark"), "spark arrived");
    assert_eq!(alpha_sum(&eng, "comet"), alpha_sum(&galaxy, "comet"), "comet arrived");
    let gap = spread(&heads(&eng, "sky"), &heads(&galaxy, "sky"));
    assert!(gap < 1.0, "sky rests at the galaxy's placement ({gap} px off)");
}

#[test]
fn paperclip_mode_follows_the_destination_river_both_ways() {
    let probe = |mode: &str, from: usize, to: usize| {
        let mut e = voyage_engine(&voyage());
        assert!(e.set_transition(mode, 1.0, 0.0, 6));
        between(&mut e, from, to, 0.35);
        (heads(&e, "leaf"), heads(&e, "spark"))
    };
    // Into the galaxy: its `drift` preset rides the loops river.
    let pc = probe("paperclip", BOAT, GALAXY);
    assert_eq!(pc, probe("loops", BOAT, GALAXY), "boat→galaxy follows `drift`");
    let swirl = probe("swirl", BOAT, GALAXY);
    assert!(spread(&pc.0, &swirl.0) > 1.0 && spread(&pc.1, &swirl.1) > 1.0, "not the book default");
    // Back to the boat: no scene change, so the book's `breeze` (swirl).
    let pc = probe("paperclip", GALAXY, BOAT);
    assert_eq!(pc, probe("swirl", GALAXY, BOAT), "galaxy→boat follows `breeze`");
    let loops = probe("loops", GALAXY, BOAT);
    assert!(spread(&pc.0, &loops.0) > 1.0 && spread(&pc.1, &loops.1) > 1.0, "not the galaxy's preset");
}

#[test]
fn explicit_preview_modes_override_the_book_change() {
    let bare = voyage_unchanged();
    for mode in ["original", "wind", "swirl", "dissolve", "starry"] {
        for (from, to) in [(BOAT, GALAXY), (GALAXY, BOAT)] {
            for p in [0.2, 0.6] {
                let mut with = voyage_engine(&voyage());
                let mut without = voyage_engine(&bare);
                assert!(with.set_transition(mode, 1.5, 0.3, 4));
                assert!(without.set_transition(mode, 1.5, 0.3, 4));
                assert_eq!(
                    between(&mut with, from, to, p),
                    between(&mut without, from, to, p),
                    "{mode} {from}→{to} @ {p} ignores the book's change"
                );
            }
        }
    }
}

#[test]
fn one_sided_exit_and_enter_keep_their_phase_timing() {
    // boat→galaxy lasts 4.2 s: `old` fades out over 1..2 s, `comet` fades in over 2..3 s.
    let at = |secs: f64| {
        let mut e = voyage_engine(&voyage());
        assert!(e.set_transition("paperclip", 1.0, 0.0, 2));
        between(&mut e, BOAT, GALAXY, secs / 4.2);
        (alpha_sum(&e, "old"), alpha_sum(&e, "comet"))
    };
    let (old_full, _) = at(0.0);
    let (_, comet_full) = at(4.2);
    assert!(old_full > 0 && comet_full > 0);
    // Before either phase starts.
    assert_eq!(at(0.5), (old_full, 0), "old waits its 1 s delay; comet has not begun");
    // `old` mid-exit, `comet` still waiting.
    let (old_mid, comet) = at(1.5);
    assert!(old_mid > 0 && old_mid < old_full, "old is fading ({old_mid} of {old_full})");
    assert_eq!(comet, 0, "comet waits its 2 s delay");
    // `old` gone, `comet` mid-enter.
    let (old_gone, comet_mid) = at(2.5);
    assert_eq!(old_gone, 0, "old's exit ended at 2 s");
    assert!(comet_mid > 0 && comet_mid < comet_full, "comet is fading in ({comet_mid} of {comet_full})");
    // Both phases done well before the turn ends.
    assert_eq!(at(3.5), (0, comet_full), "comet's enter ended at 3 s");
}

#[test]
fn step_between_allocates_nothing_per_frame() {
    let mut eng = voyage_engine(&voyage());
    assert!(eng.set_transition("paperclip", 1.0, 0.0, 12));
    let pairs = [(BOAT, GALAXY), (GALAXY, BOAT), (BOAT, HARBOUR), (HARBOUR, GALAXY), (GALAXY, HARBOUR)];
    let allocs = measure(|| {
        for f in 0..150 {
            let (from, to) = pairs[f / 30];
            let p = (f % 30) as f64 / 29.0;
            let summary = eng.step_between(f as f64 / 60.0, 1.0 / 60.0, W, H, from, to, p, f % 7 == 0);
            std::hint::black_box(summary.instance_count);
            std::hint::black_box(eng.instance_bytes());
            std::hint::black_box(eng.transition_duration(from, to));
        }
    })
    .count_total;
    assert_eq!(allocs, 0, "150 direct-swap frames allocated {allocs} times on the heap (expected 0)");
}

// ---- Direct swap of one instance between two different authored paintings ----

/// One tiny stationary dot, centred, in a single pigment.
fn dot(pigment: &str) -> Value {
    json!({ "width": 100, "height": 100, "palette": [pigment], "x": [50.0], "y": [50.0] })
}

/// `ship` is a red dot on the boat, a blue dot (its `other` form) in the galaxy, and sits
/// somewhere else entirely in the harbour, which a direct swap must never visit.
fn ship_voyage() -> Value {
    json!({
        "paintings": { "red": dot("#ff0000"), "blue": dot("#0000ff") },
        "entities": {
            "ship": { "forms": { "main": { "painting": "red" }, "other": { "painting": "blue" } } }
        },
        "scenes": [
            { "name": "boat", "holds": { "ship": { "at": [-0.2, 0.0], "size": 0.3 } } },
            { "name": "harbour", "holds": { "ship": { "at": [0.35, 0.3], "size": 0.3 } } },
            { "name": "galaxy", "holds": { "ship": { "as": "other", "at": [0.2, 0.1], "size": 0.3 } } }
        ]
    })
}

type Mark = ([f32; 2], [u8; 3], u8);

/// `(head, rgb, alpha)` of each of `ship`'s marks.
fn ship_marks(eng: &BrushworkEngine) -> Vec<Mark> {
    let hs = heads(eng, "ship");
    bytes_of(eng, "ship")
        .chunks(BRUSHWORK_INSTANCE_STRIDE_BYTES)
        .zip(hs)
        .map(|(c, h)| (h, [c[24], c[25], c[26]], c[27]))
        .collect()
}

/// `(head, rgb)` of the marks carrying any ink.
fn lit(marks: &[Mark]) -> Vec<([f32; 2], [u8; 3])> {
    marks.iter().filter(|m| m.2 > 0).map(|m| (m.0, m.1)).collect()
}

fn dist(a: [f32; 2], b: [f32; 2]) -> f32 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

#[test]
fn direct_swap_crossfades_two_paintings_at_one_gliding_placement() {
    let book = ship_voyage();
    let settled = |story: f64| {
        let mut e = voyage_engine(&book);
        frame(&mut e, story, 0.5);
        lit(&ship_marks(&e))
    };
    let (boat_lit, galaxy_lit) = (settled(0.0), settled(1.0));
    assert_eq!(boat_lit.len(), 1, "the boat shows one red mark");
    assert_eq!(galaxy_lit.len(), 1, "the galaxy shows one blue mark");
    let (boat_at, red) = boat_lit[0];
    let (galaxy_at, blue) = galaxy_lit[0];
    assert_ne!(red, blue, "the two paintings differ in pigment");
    let glide = dist(boat_at, galaxy_at);
    assert!(glide > 50.0, "boat and galaxy place the ship apart ({glide} px)");

    for mode in ["starry", "paperclip"] {
        let fresh = || {
            let mut e = voyage_engine(&book);
            assert!(e.set_transition(mode, 1.0, 0.0, 9));
            e
        };
        let mut prev_red = u32::MAX;
        for k in 0..=20 {
            let p = k as f64 / 20.0;
            let mut e = fresh();
            between(&mut e, BOAT, GALAXY, p);
            let marks = ship_marks(&e);
            if k == 0 {
                assert_eq!(lit(&marks), boat_lit, "{mode} @ 0 is the boat");
            }
            if k == 20 {
                assert_eq!(lit(&marks), galaxy_lit, "{mode} @ 1 is the galaxy");
            }
            let ink: u32 = marks.iter().map(|m| m.2 as u32).sum();
            assert!(ink > 0, "{mode} @ {p}: the ship never vanishes");
            // One range covers both paintings' marks.
            let idx = e.entity_index_of("ship").expect("ship") as u32;
            let runs = e.entity_ranges().iter().filter(|r| r.entity_index == idx).count();
            assert_eq!(runs, 1, "{mode} @ {p}: one run for the ship");
            let red_ink: u32 = marks.iter().filter(|m| m.1 == red).map(|m| m.2 as u32).sum();
            assert!(red_ink <= prev_red, "{mode} @ {p}: red only fades out ({red_ink} after {prev_red})");
            prev_red = red_ink;
            if k != 10 {
                continue;
            }
            // Midway: both paintings drawn at one shared placement, gliding, never offstage.
            let (r, b): (Vec<&Mark>, Vec<&Mark>) = marks.iter().filter(|m| m.2 > 0).partition(|m| m.1 == red);
            assert!(!r.is_empty() && !b.is_empty(), "{mode} @ 0.5: both paintings show");
            assert!(b.iter().all(|m| m.1 == blue), "{mode} @ 0.5: only red and blue marks");
            let gap = dist(r[0].0, b[0].0);
            assert!(gap < 1.0, "{mode} @ 0.5: both marks share one placement ({gap} px apart)");
            let at = r[0].0;
            assert!(
                dist(at, boat_at).min(dist(at, galaxy_at)) > 5.0,
                "{mode} @ 0.5: the shared placement glides between the scenes"
            );
            assert!(
                dist(at, boat_at) < glide + 1.0 && dist(at, galaxy_at) < glide + 1.0,
                "{mode} @ 0.5: the ship stays between its placements, not offstage ({at:?})"
            );
            // Combined bounds hold both marks.
            let bd = e.entity_bounds().iter().find(|x| x.entity_index == idx).expect("bounds");
            assert!(bd.visible > 0, "{mode} @ 0.5: the ship is visible");
            for m in r.iter().chain(&b) {
                let [x, y] = m.0;
                assert!(
                    x >= bd.min_x - 0.5 && x <= bd.max_x + 0.5 && y >= bd.min_y - 0.5 && y <= bd.max_y + 0.5,
                    "{mode} @ 0.5: bounds cover every mark ({x}, {y})"
                );
            }
        }
    }

    // Repeated direct swaps, both ways and both modes, allocate nothing.
    for mode in ["starry", "paperclip"] {
        let mut eng = voyage_engine(&book);
        assert!(eng.set_transition(mode, 1.0, 0.0, 9));
        let allocs = measure(|| {
            for f in 0..120 {
                let p = (f % 30) as f64 / 29.0;
                let (from, to) = if (f / 30) % 2 == 0 { (BOAT, GALAXY) } else { (GALAXY, BOAT) };
                let s = eng.step_between(f as f64 / 60.0, 1.0 / 60.0, W, H, from, to, p, false);
                std::hint::black_box(s.instance_count);
                std::hint::black_box(eng.entity_bounds());
            }
        })
        .count_total;
        assert_eq!(allocs, 0, "{mode}: repeated boat⇄galaxy swaps allocated {allocs} times (expected 0)");
    }
}
