//! Zero heap allocations where the player promises them, counted rather than assumed with the
//! `allocation-counter` dev-dependency's safe `measure` (no `unsafe` here; the crate keeps
//! `#![forbid(unsafe_code)]`):
//! - the per-draw uniform reads after [`Player::frame`]: `packed_rows`, `packed_floats`, `lt_dials`
//!   and `write_packed` into a host buffer;
//! - [`FrameAt::write_packed`] from a frame rendered for a controlled time, repeated per upload.
//!
//! Making a frame (`frame`, `render_frame_at`) builds a plan and allocates; it is not measured.
//! Everything is measured inside one test, one section after another, so no other test allocates
//! while a count runs.
//!
//! [`FrameAt::write_packed`]: dotwork_player_ffi::FrameAt::write_packed

#![forbid(unsafe_code)]

use std::fs;
use std::hint::black_box;

use allocation_counter::measure;
use dotwork_player_ffi::{Player, PlayerOptions};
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
