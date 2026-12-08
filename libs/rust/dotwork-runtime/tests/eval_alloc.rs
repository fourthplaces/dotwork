//! Zero heap allocations where the evaluator promises them, counted rather than assumed with the
//! `allocation-counter` dev-dependency's safe `measure` (no `unsafe` here; the library keeps
//! `#![forbid(unsafe_code)]`):
//! - packing every dial type into a caller's buffer: `pack_lt_dials_into`, `pack_wgsl_params_into`
//!   and `pack_wgsl_params_rows_into`, with a layout computed once beforehand;
//! - a runtime's per-draw uniform reads after a frame: `packed_rows`, `packed_floats`, `lt_dials` and
//!   `write_packed`, and a plan's own `packed_floats` and `write_packed`;
//! - the native hot path's every frame, `FramePlan::eval_frame` into a caller's arena: the first
//!   frame, the frame after a control, frames mid-interruption (a legacy curve and a skin spring
//!   cut off mid-flight), frames while a lagging driver moves a param under a moving state, frames
//!   mid scene blend, and settled frames. Each measured frame's params are then checked against
//!   [`LiveRuntime::evaluate`]'s, bit for bit.
//!
//! Building a plan (`evaluate`, `FramePlan::compile` and `FramePlan::prepare`, which a control runs)
//! allocates and is not measured; only what a host repeats per draw after it is. Everything is
//! measured inside one test, one section after another, so no other test allocates while a count
//! runs.

#![forbid(unsafe_code)]

use std::collections::BTreeMap;
use std::fs;
use std::hint::black_box;

use allocation_counter::measure;
use dotwork_runtime::eval::{
    pack_lt_dials, pack_lt_dials_into, pack_wgsl_params, pack_wgsl_params_into, pack_wgsl_params_rows_into,
    wgsl_params_layout, CueClock, CueClockMode, DialSpec, DialType, FeedbackSpec, FrameClock, FramePlan, LiveRuntime,
    ModuleSet, OnResize, ParamPacking, PassSpec, RenderDocument, SceneTransitionRequest, Surface,
};
use serde_json::{json, Map, Value};

#[test]
fn per_draw_work_allocates_nothing() {
    the_counter_sees_allocations();
    packing_into_a_callers_buffer_allocates_nothing();
    uniform_reads_after_a_frame_allocate_nothing();
    evaluated_frames_allocate_nothing();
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

// MARK: - The hot path's frames

/// A module whose layer moves a colour, a number and a vector on physical springs, mixing in OKLab.
fn springs() -> Value {
    json!({
        "schema": "render-module/v2",
        "id": "glow",
        "mixSpace": "oklab",
        "inputs": [{"id": "tap", "port": "signal", "kind": "trigger"}],
        "params": [
            {"id": "ink", "type": "color", "default": "#2040ff"},
            {"id": "size", "type": "number", "min": 0, "max": 2, "step": 0.01, "default": 0.5},
            {"id": "offset", "type": "vec2", "default": [0, 0]}
        ],
        "states": [
            {"id": "rest", "layer": "pulse", "values": {"ink": "#2040ff", "size": 0.5, "offset": [0, 0]}},
            {"id": "lit", "layer": "pulse", "values": {"ink": "#ff8020", "size": 1.5, "offset": [0.25, -0.5]}}
        ],
        "transitions": [
            {"from": "rest", "to": "lit", "layer": "pulse", "when": "tap", "motion": {"kind": "spring", "duration": 0.8, "bounce": 0.3}},
            {"from": "lit", "to": "rest", "layer": "pulse", "when": "tap", "motion": {"kind": "spring", "duration": 0.6, "bounce": -0.4}}
        ],
        "layers": [{"id": "pulse", "dials": ["ink", "size", "offset"], "initial": "rest"}]
    })
}

fn at(t: f64) -> FrameClock {
    FrameClock {
        transition_secs: t,
        cue_clock: CueClock { mode: CueClockMode::FreeRunning, secs: t },
        ambient_secs: t,
        since_last_input_secs: t,
        calm: false,
    }
}

/// The same controls on a canonical runtime and a hot one, and frames compared between them.
struct Hosts {
    doc: RenderDocument,
    modules: ModuleSet,
    surface: Surface,
    canon: LiveRuntime,
    hot: LiveRuntime,
    plan: FramePlan,
    arena: Vec<u8>,
    frame_index: u32,
}

impl Hosts {
    fn control(&mut self, t: f64, f: impl Fn(&mut LiveRuntime, &RenderDocument, &ModuleSet, &FrameClock)) {
        self.plan.land_ended(&mut self.hot);
        let c = at(t);
        f(&mut self.canon, &self.doc, &self.modules, &c);
        f(&mut self.hot, &self.doc, &self.modules, &c);
        self.canon.evaluate(&self.doc, &self.modules, &c, &self.surface);
        self.plan.prepare(&mut self.hot, &self.doc, &self.modules, &c, &self.surface).expect("prepare");
    }

    /// One measured frame: it allocates nothing and writes the canonical params.
    fn frame(&mut self, t: f64, what: &str) {
        let c = at(t);
        let (plan, modules, surface, arena, index) =
            (&mut self.plan, &self.modules, &self.surface, &mut self.arena, self.frame_index);
        let mut written = 0;
        let n = measure(|| {
            let write = plan.eval_frame(modules, &c, surface, index, arena).expect("frame");
            written = write.passes.len();
            black_box(write.passes);
        })
        .count_total;
        assert_eq!(n, 0, "{what} (t = {t}) allocated {n} times");
        assert_eq!(written, 5);
        self.frame_index += 1;

        self.canon.evaluate(&self.doc, &self.modules, &c, &self.surface);
        for layout in self.plan.layouts() {
            let node = layout.spec.node.as_str();
            let got: Vec<f32> = self.arena[layout.params.clone()]
                .chunks_exact(4)
                .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
                .collect();
            let want: Vec<f32> = match layout.spec.packing {
                ParamPacking::Std140 => self.canon.packed_floats(node).expect(node).to_vec(),
                ParamPacking::Float4PerDial => self.canon.lt_dials(node).expect(node).as_flattened().to_vec(),
            };
            let same = got.len() == want.len() && got.iter().zip(&want).all(|(g, w)| g.to_bits() == w.to_bits());
            assert!(same, "{what} (t = {t}), pass {}: hot {got:?}, canonical {want:?}", layout.spec.id);
        }
    }
}

fn evaluated_frames_allocate_nothing() {
    let mut modules = ModuleSet::new();
    for m in [manifest("tide-wgsl"), manifest("currents-wgsl"), springs()] {
        modules.insert_manifest(&m).expect("module");
    }
    let doc = RenderDocument::from_value(&json!({
        "schema": "render-document/v2",
        "id": "hot",
        "nodes": [
            {"id": "fg", "module": "tide-wgsl", "params": {"bands": 12}},
            {"id": "bg", "module": "currents-wgsl", "preset": "cyan-wake"},
            {"id": "glow", "module": "glow"}
        ],
        "edges": [{"from": {"node": "bg", "port": "out"}, "to": {"node": "fg", "port": "in"}}],
        "output": {"node": "fg", "port": "out"},
        "scenes": [{"id": "dawn", "body": {"kind": "overrides",
            "params": {"fg": {"top": "#ffd1dc"}, "bg": {"tilt": 30}, "glow": {"size": 1.0}}}}],
        "drivers": [
            {"id": "wobble-follows-progress", "driver": "progress", "kind": "scalar",
             "target": {"node": "fg", "param": "wobble"}, "input_range": [0, 1], "output_range": [0.2, 0.8],
             "curve": "linear", "filter": {"filter": "lag", "attack_secs": 0.5, "release_secs": 0.25}}
        ]
    }))
    .expect("document");
    let surface = Surface { width: 390.0, height: 844.0, backing_scale: 3.0, mm_per_px: Some(0.07) };
    let passes = [
        PassSpec {
            scale: 0.5,
            feedback: Some(FeedbackSpec { on_resize: OnResize::Resample, warmup_frames: 8 }),
            ..PassSpec::live("sim", "glow")
        },
        PassSpec::live("bg", "bg"),
        PassSpec::live("fg", "fg"),
        PassSpec { packing: ParamPacking::Float4PerDial, ..PassSpec::live("fg-dials", "fg") },
        PassSpec { packing: ParamPacking::Float4PerDial, ..PassSpec::live("glow-dials", "glow") },
    ];
    let mut plan = FramePlan::compile(&doc, &modules, &passes, &BTreeMap::new(), -1.0, 256).expect("compile");
    let (mut canon, mut hot) = (LiveRuntime::new(), LiveRuntime::new());
    canon.evaluate(&doc, &modules, &at(0.0), &surface);
    plan.prepare(&mut hot, &doc, &modules, &at(0.0), &surface).expect("prepare");
    let arena = vec![0u8; plan.arena_len()];
    let mut h = Hosts { doc, modules, surface, canon, hot, plan, arena, frame_index: 0 };

    let tap = |node: &'static str| {
        move |rt: &mut LiveRuntime, doc: &RenderDocument, modules: &ModuleSet, c: &FrameClock| {
            assert!(rt.trigger_input(doc, modules, node, "tap", c));
        }
    };
    let drive = |value: f64| {
        move |rt: &mut LiveRuntime, doc: &RenderDocument, modules: &ModuleSet, c: &FrameClock| {
            rt.set_driver(doc, modules, "progress", value, c).expect("progress");
        }
    };

    h.frame(0.0, "the first frame");
    h.frame(1.0 / 60.0, "an idle frame");
    // A legacy curve and a skin spring start.
    h.control(0.5, tap("fg"));
    h.control(0.5, tap("glow"));
    h.frame(0.5 + 1.0 / 60.0, "the frame after a control");
    h.frame(0.7, "a frame mid-curve and mid-spring");
    // Both cut off mid-flight: the spring carries its velocity, the curve its values.
    h.control(0.8, tap("glow"));
    h.control(0.8, tap("fg"));
    for t in [0.81, 0.85, 0.95, 1.1] {
        h.frame(t, "a frame mid-interruption");
    }
    // A driver set, then re-aimed: its lag filter moves wobble while bg's water state moves.
    h.control(1.2, drive(0.2));
    h.control(1.3, drive(0.9));
    h.control(1.3, tap("bg"));
    let mut t = 1.3;
    while t < 2.2 {
        h.frame(t, "a frame with a lagging driver under a moving state");
        t += 1.0 / 30.0;
    }
    // A scene blend, with the spring moving under it.
    h.control(2.2, |rt: &mut LiveRuntime, doc: &RenderDocument, modules: &ModuleSet, c: &FrameClock| {
        rt.go_to_scene(doc, modules, "dawn", &SceneTransitionRequest::default(), c).expect("dawn");
    });
    h.frame(2.25, "a frame mid scene blend");
    h.control(2.3, tap("glow"));
    for t in [2.35, 2.5, 2.7] {
        h.frame(t, "a frame mid scene blend");
    }
    // Settled: the scene landed, springs and curves at rest, the lag filter arrived; only the
    // drift loop still moves.
    for t in [6.0, 6.5, 14.0] {
        h.frame(t, "a settled frame");
    }
}
