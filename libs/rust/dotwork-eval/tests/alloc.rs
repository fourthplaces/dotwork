//! Zero heap allocations where the evaluator promises them, counted rather than assumed with the
//! `allocation-counter` dev-dependency's safe `measure` (no `unsafe` here; the library keeps
//! `#![forbid(unsafe_code)]`):
//! - packing every dial type into a caller's buffer: `pack_lt_dials_into`, `pack_wgsl_params_into`
//!   and `pack_wgsl_params_rows_into`, with a layout computed once beforehand;
//! - a runtime's per-draw uniform reads after a frame: `packed_rows`, `packed_floats`, `lt_dials` and
//!   `write_packed`, and a plan's own `packed_floats` and `write_packed`.
//!
//! Building a plan (`evaluate`) allocates and is not measured; only what a host repeats per draw
//! after it is. Everything is measured inside one test, one section after another, so no other test
//! allocates while a count runs.

#![forbid(unsafe_code)]

use std::fs;
use std::hint::black_box;

use allocation_counter::measure;
use dotwork_eval::{
    pack_lt_dials, pack_lt_dials_into, pack_wgsl_params, pack_wgsl_params_into, pack_wgsl_params_rows_into,
    wgsl_params_layout, CueClock, CueClockMode, DialSpec, DialType, FrameClock, LiveRuntime, ModuleSet,
    RenderDocument, Surface,
};
use serde_json::{json, Map, Value};

#[test]
fn per_draw_work_allocates_nothing() {
    the_counter_sees_allocations();
    packing_into_a_callers_buffer_allocates_nothing();
    uniform_reads_after_a_frame_allocate_nothing();
}

fn the_counter_sees_allocations() {
    let mut v = Vec::new();
    assert!(measure(|| v = black_box(vec![1u8; 64])).count_total >= 1, "a Vec allocates");
    assert_eq!(v.len(), 64);
    assert_eq!(measure(|| black_box(())).count_total, 0);
}

// MARK: - Packing into a caller's buffer

fn every_dial_type() -> (Vec<DialSpec>, Map<String, Value>) {
    let specs = vec![
        DialSpec::new("amount", DialType::Number, json!(0.5)).with_range(Some(0.0), Some(1.0), Some(0.01)),
        DialSpec::new("grain", DialType::Bool, json!(true)),
        DialSpec::new("ink", DialType::Color, json!("#c9a3ea")),
        DialSpec::new("shape", DialType::Choice, json!("bands")).with_options(&["bands", "rings"]),
        DialSpec::new("seed", DialType::Seed, json!("a1")),
        DialSpec::new("offset", DialType::Vec2, json!([0.25, -0.5])),
        DialSpec::new("light", DialType::Vec3, json!([0.1, 0.2, 0.3])),
        DialSpec::new(
            "camera",
            DialType::Camera3d,
            json!({"yaw_deg": 30, "pitch_deg": 12, "distance": 4, "fov_deg": 40, "target": [0, 1, 0]}),
        ),
    ];
    let values = json!({
        "amount": 0.75,
        "ink": " #B9EAA3",
        "shape": "rings",
        "seed": "story-104",
        "offset": [1, 2],
        "camera": {"yaw_deg": -170, "pitch_deg": 20, "distance": 6, "fov_deg": 35, "target": [0.5, 0, -1]}
    });
    (specs, values.as_object().cloned().expect("values"))
}

fn packing_into_a_callers_buffer_allocates_nothing() {
    let (specs, values) = every_dial_type();
    let layout = wgsl_params_layout(&specs);
    let mut floats = vec![0.0f32; layout.floats];
    let mut rows = vec![[0.0f32; 4]; layout.floats / 4];
    let mut dials = vec![[0.0f32; 4]; specs.len()];

    let mut written = 0;
    let n = measure(|| {
        for _ in 0..1000 {
            pack_wgsl_params_into(black_box(&values), black_box(&specs), &layout, &mut floats);
            pack_wgsl_params_rows_into(black_box(&values), black_box(&specs), &layout, &mut rows);
            written = pack_lt_dials_into(black_box(&values), black_box(&specs), &mut dials);
            black_box((&floats, &rows, &dials));
        }
    })
    .count_total;
    assert_eq!(n, 0, "1000 rounds of packing every dial type allocated {n} times");
    assert_eq!(written, specs.len());

    // The same values as the allocating forms.
    assert_eq!(floats, pack_wgsl_params(&values, &specs).floats);
    assert_eq!(rows.as_flattened(), floats.as_slice());
    assert_eq!(dials, pack_lt_dials(&values, &specs));
}

// MARK: - Per-draw reads after a frame

const MODULES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../render-host/assets/modules");

fn manifest(id: &str) -> Value {
    let path = format!("{MODULES}/{id}/module.json");
    let text = fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {path}: {e}"));
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("{id}: {e}"))
}

fn uniform_reads_after_a_frame_allocate_nothing() {
    let mut modules = ModuleSet::new();
    for id in ["tide-wgsl", "currents-wgsl"] {
        modules.insert_manifest(&manifest(id)).expect(id);
    }
    let doc = RenderDocument::from_value(&json!({
        "schema": "render-document/v2",
        "id": "reads",
        "nodes": [
            {"id": "fg", "module": "tide-wgsl", "params": {"bands": 12}},
            {"id": "bg", "module": "currents-wgsl", "preset": "cyan-wake"}
        ],
        "edges": [{"from": {"node": "bg", "port": "out"}, "to": {"node": "fg", "port": "in"}}],
        "output": {"node": "fg", "port": "out"}
    }))
    .expect("document");
    let clock = FrameClock {
        transition_secs: 2.0,
        cue_clock: CueClock { mode: CueClockMode::FreeRunning, secs: 2.0 },
        ambient_secs: 2.0,
        since_last_input_secs: 2.0,
        calm: false,
    };
    let surface = Surface { width: 390.0, height: 844.0, backing_scale: 2.0, mm_per_px: Some(0.1) };
    let mut rt = LiveRuntime::new();
    let plan = rt.evaluate(&doc, &modules, &clock, &surface);

    let mut buffer = [0.0f32; 256];
    let mut sums = [0usize; 6];
    let n = measure(|| {
        for _ in 0..1000 {
            for node in ["fg", "bg"] {
                let node = black_box(node);
                sums[0] += rt.packed_rows(node).map_or(0, <[[f32; 4]]>::len);
                sums[1] += rt.packed_floats(node).map_or(0, <[f32]>::len);
                sums[2] += rt.lt_dials(node).map_or(0, <[[f32; 4]]>::len);
                sums[3] += rt.write_packed(node, &mut buffer).unwrap_or(0);
                sums[4] += plan.packed_floats(node).map_or(0, <[f32]>::len);
                sums[5] += plan.write_packed(node, &mut buffer).unwrap_or(0);
                black_box(&buffer);
            }
        }
    })
    .count_total;
    assert_eq!(n, 0, "1000 rounds of uniform reads allocated {n} times");

    // They read what the plan packed.
    let floats = |node: &str| plan.pass(node).expect(node).packed.floats.len();
    let per_round = floats("fg") + floats("bg");
    assert!(per_round > 0, "both nodes pack floats");
    assert_eq!(sums[1], 1000 * per_round);
    assert_eq!(sums[0] * 4, sums[1]);
    assert_eq!((sums[3], sums[4], sums[5]), (sums[1], sums[1], sums[1]));
    assert!(sums[2] > 0);
    assert_eq!(rt.packed_floats("bg"), plan.packed_floats("bg"));
}
