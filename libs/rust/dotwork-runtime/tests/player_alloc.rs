//! Zero heap allocations where the player promises them, counted rather than assumed with the
//! `allocation-counter` dev-dependency's safe `measure` (no `unsafe` here; the crate keeps
//! `#![forbid(unsafe_code)]`):
//! - the per-draw uniform reads after [`Player::frame`]: `packed_rows`, `packed_floats`, `lt_dials`
//!   and `write_packed` into a host buffer;
//! - [`FrameAt::write_packed`] from a frame rendered for a controlled time, repeated per upload;
//! - the native hot path, [`Player::eval_frame_into`], on a package skin with a half-scale feedback
//!   pass and a full-size pass (tests/recipe/mod.rs): the first frame, springs in flight, a spring
//!   interrupted mid-flight, state motion under drivers the host sets every frame, a scene
//!   transition, and settled frames, each checked bit for bit against the canonical frame.
//!
//! Making a frame (`frame`, `render_frame_at`) builds a plan and allocates, and so does a control
//! (it prepares the hot path again); neither is measured. Everything is measured inside one test,
//! one section after another, so no other test allocates while a count runs.
//!
//! [`FrameAt::write_packed`]: dotwork_runtime::player::FrameAt::write_packed

#![forbid(unsafe_code)]

mod recipe;

use std::fs;
use std::hint::black_box;

use allocation_counter::measure;
use dotwork_runtime::player::{Player, PlayerOptions, DEFAULT_OFFSET_ALIGNMENT};
use serde_json::{json, Value};

const ASSETS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../render-host/assets");

fn manifest(id: &str) -> Value {
    let path = format!("{ASSETS}/modules/{id}/module.json");
    let text = fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {path}: {e}"));
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("{id}: {e}"))
}

/// tide (fg) over currents (bg) as a render-bundle/v2, with a scene to move through.
fn player() -> Player {
    let bundle = json!({
        "schema": "render-bundle/v2",
        "document": {
            "schema": "render-document/v2",
            "id": "uploads",
            "nodes": [
                {"id": "fg", "module": "tide-wgsl", "params": {"bands": 12}},
                {"id": "bg", "module": "currents-wgsl", "preset": "cyan-wake"}
            ],
            "edges": [{"from": {"node": "bg", "port": "out"}, "to": {"node": "fg", "port": "in"}}],
            "output": {"node": "fg", "port": "out"},
            "scenes": [{"id": "dusk", "label": "Dusk", "body": {"kind": "overrides", "params": {"bg": {"tilt": 70}}}}]
        },
        "modules": {"tide-wgsl": manifest("tide-wgsl"), "currents-wgsl": manifest("currents-wgsl")}
    });
    Player::from_json(&bundle.to_string(), PlayerOptions::default()).expect("player")
}

#[test]
fn per_draw_work_allocates_nothing() {
    the_counter_sees_allocations();
    uniform_reads_after_a_frame_allocate_nothing();
    uploads_from_a_controlled_frame_allocate_nothing();
    hot_path_frames_allocate_nothing();
}

fn the_counter_sees_allocations() {
    let mut v = Vec::new();
    assert!(measure(|| v = black_box(vec![1u8; 64])).count_total >= 1, "a Vec allocates");
    assert_eq!(v.len(), 64);
    assert_eq!(measure(|| black_box(())).count_total, 0);
}

fn uniform_reads_after_a_frame_allocate_nothing() {
    let mut p = player();
    p.set_surface(390.0, 844.0, 3.0, Some(0.2));
    p.go_to_scene("dusk", None).expect("dusk");
    p.advance(0.25);
    let plan = p.frame().clone();

    let mut buffer = [0.0f32; 256];
    let mut sums = [0usize; 4];
    let n = measure(|| {
        for _ in 0..1000 {
            for node in ["fg", "bg"] {
                let node = black_box(node);
                sums[0] += p.packed_rows(node).map_or(0, <[[f32; 4]]>::len);
                sums[1] += p.packed_floats(node).map_or(0, <[f32]>::len);
                sums[2] += p.lt_dials(node).map_or(0, <[[f32; 4]]>::len);
                sums[3] += p.write_packed(node, &mut buffer).unwrap_or(0);
                black_box(&buffer);
            }
        }
    })
    .count_total;
    assert_eq!(n, 0, "1000 rounds of uniform reads allocated {n} times");

    // They read the frame just drawn, mid-transition.
    assert!(plan.transition.is_some());
    let per_round = plan.passes.iter().map(|pass| pass.packed.floats.len()).sum::<usize>();
    assert!(per_round > 0);
    assert_eq!((sums[1], sums[3]), (1000 * per_round, 1000 * per_round));
    assert_eq!(sums[0] * 4, sums[1]);
    assert!(sums[2] > 0);
    assert_eq!(p.packed_floats("bg"), plan.packed_floats("bg"));
}

fn uploads_from_a_controlled_frame_allocate_nothing() {
    let mut p = player();
    p.go_to_scene("dusk", None).expect("dusk");
    p.set_time(2.0);
    let frame = p.render_frame_at(0.3).expect("frame");
    assert!(frame.plan.transition.is_some(), "mid-transition");

    let mut buffer = [0.0f32; 256];
    let mut written = 0;
    let n = measure(|| {
        for _ in 0..1000 {
            written = frame.write_packed(black_box("bg"), &mut buffer).unwrap_or(0);
            black_box(&buffer);
        }
    })
    .count_total;
    assert_eq!(n, 0, "1000 uploads allocated {n} times");
    let floats = frame.plan.packed_floats("bg").expect("bg");
    assert_eq!(written, floats.len());
    assert_eq!(&buffer[..written], floats);
}

/// One hot-path frame with [`Player::eval_frame_into`] counted, then the canonical frame at the
/// same clock: every pass's params in the arena equal its node's packed params, bit for bit.
fn hot_frame(p: &mut Player, arena: &mut [u8], what: &str) {
    let mut passes = 0;
    let n = measure(|| {
        let write = p.eval_frame_into(black_box(&mut *arena)).expect("frame");
        passes = write.passes.len();
    })
    .count_total;
    assert_eq!(n, 0, "{what}: eval_frame_into allocated {n} times");
    assert_eq!(passes, 2, "{what}");
    p.frame();
    let plan = p.frame_plan().expect("open");
    for layout in plan.layouts() {
        let node = layout.spec.node.as_str();
        let got = recipe::floats(&arena[layout.params.clone()]);
        let want = p.packed_floats(node).expect(node);
        assert_eq!(got.len(), want.len(), "{what}: pass {}", layout.spec.id);
        for (i, (g, w)) in got.iter().zip(want).enumerate() {
            assert_eq!(g.to_bits(), w.to_bits(), "{what}: pass {} float {i}: hot {g}, canonical {w}", layout.spec.id);
        }
    }
}

fn hot_path_frames_allocate_nothing() {
    let mut p = Player::from_json(&recipe::harbor_bundle().to_string(), PlayerOptions::default()).expect("player");
    p.set_surface(390.0, 844.0, 2.0, Some(0.2));
    let len = p.open_frame_plan(-1.0, DEFAULT_OFFSET_ALIGNMENT).expect("open");
    let mut arena = vec![0u8; len];

    hot_frame(&mut p, &mut arena, "the first frame");
    p.advance(1.0 / 60.0);
    hot_frame(&mut p, &mut arena, "the second frame");

    // Taps start motion on both passes' nodes; a second tap interrupts paint's mid-flight.
    assert!(p.fire_cue("lift").expect("lift"));
    assert!(p.fire_cue("stir").expect("stir"));
    for i in 0..6 {
        p.advance(0.05);
        hot_frame(&mut p, &mut arena, &format!("in flight, frame {i}"));
    }
    assert!(p.fire_cue("lift").expect("interrupt"));
    for i in 0..6 {
        p.advance(0.05);
        hot_frame(&mut p, &mut arena, &format!("interrupted, frame {i}"));
    }

    // Drivers the host sets every frame while that motion runs: progress through its lag filter
    // onto paint's wobble, and scroll blending paint's page layer between its states.
    for i in 0..30 {
        let x = f64::from(i) / 29.0;
        p.set_driver("progress", x).expect("progress");
        p.set_driver("scroll", 1.0 - x).expect("scroll");
        p.advance(1.0 / 30.0);
        hot_frame(&mut p, &mut arena, &format!("driven, frame {i}"));
    }

    // A scene transition in flight (the default Smooth takes 0.55 s).
    p.go_to_scene("dusk", None).expect("dusk");
    for i in 0..4 {
        p.advance(0.05);
        hot_frame(&mut p, &mut arena, &format!("to dusk, frame {i}"));
    }
    assert!(p.frame().transition.is_some(), "the scene is still moving");

    // Settled: every tap's motion, the lag filter and the scene transition at rest.
    for _ in 0..40 {
        p.advance(0.25);
    }
    for i in 0..3 {
        p.advance(1.0 / 60.0);
        hot_frame(&mut p, &mut arena, &format!("settled, frame {i}"));
    }
    assert!(p.frame().transition.is_none(), "the scene landed");
}
