//! The native hot path ([`FramePlan`]) against the canonical evaluator, through the public API:
//! - every frame's packed params equal [`LiveRuntime::evaluate`]'s bit for bit, std140 and FlatDials,
//!   over a script of legacy curves and their interruptions, skin springs mixing colours in OKLab
//!   and in sRGB (with a wrapped angle taking the short way), a lagging driver re-aimed while a
//!   state moves, a blend layer, scene blends and every settlement;
//! - params go where an emitted packed layout puts them, and a layout that doesn't fit the module's
//!   params is refused with the reason; bundles without one pack by reflection, which is the
//!   shipped shader's `Params` member for member;
//! - the arena: checked before any byte is written (too short, an alignment past the address
//!   space), each pass on the device's alignment, the first frame dirty even when its bytes are
//!   all zero;
//! - frame records: bytes and offsets, physical scale and resolution per pass scale, the emitted
//!   frame layout check, feedback clear / resample / warm-up and the host clock;
//! - pass inputs: a pass samples only passes drawn before it, at their outputs.

use std::collections::BTreeMap;
use std::fs;

use dotwork_runtime::eval::{
    warmup_times, ClockState, CueClock, CueClockMode, FeedbackSpec, FrameClock, FrameError, FramePlan, FrameRecord,
    InputSource, LiveRuntime, ModuleSet, OnResize, ParamPacking, ParamsTable, PassColorSpace, PassFormat, PassInput,
    PassSpec, PassWrite, RenderDocument, SceneTransitionRequest, Surface, FEEDBACK_INPUT, FRAME_RECORD_BYTES, WARMUP_DT,
};
use dotwork_runtime::schema::CompiledShaderBundle;
use serde_json::{json, Value};

const ASSETS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../render-host/assets");

fn read(path: &str) -> String {
    fs::read_to_string(path).unwrap_or_else(|e| panic!("read {path}: {e}"))
}

fn manifest(id: &str) -> Value {
    serde_json::from_str(&read(&format!("{ASSETS}/modules/{id}/module.json"))).expect(id)
}

/// A skin-style module whose one layer moves a colour, a wrapped angle, a number, a vector and a
/// choice on physical springs, mixing colours in `mix`.
fn glow(id: &str, mix: &str) -> Value {
    json!({
        "schema": "render-module/v2",
        "id": id,
        "mixSpace": mix,
        "inputs": [{"id": "tap", "port": "signal", "kind": "trigger"}],
        "params": [
            {"id": "ink", "type": "color", "default": "#2040ff"},
            {"id": "angle", "type": "number", "min": 0, "max": 360, "step": 0.5, "wrap": 360, "default": 350},
            {"id": "size", "type": "number", "min": 0, "max": 2, "step": 0.01, "default": 0.5},
            {"id": "offset", "type": "vec2", "default": [0, 0]},
            {"id": "shape", "type": "choice", "options": ["dot", "ring"], "default": "dot"}
        ],
        "states": [
            {"id": "rest", "layer": "pulse", "values": {"ink": "#2040ff", "angle": 350, "size": 0.5, "offset": [0, 0], "shape": "dot"}},
            {"id": "lit", "layer": "pulse", "values": {"ink": "#ff8020", "angle": 10, "size": 1.5, "offset": [0.25, -0.5], "shape": "ring"}}
        ],
        "transitions": [
            {"from": "rest", "to": "lit", "layer": "pulse", "when": "tap", "motion": {"kind": "spring", "duration": 0.8, "bounce": 0.3}},
            {"from": "lit", "to": "rest", "layer": "pulse", "when": "tap",
             "motion": {"kind": "spring", "duration": 0.6, "bounce": -0.4, "delay": 0.1}}
        ],
        "layers": [{"id": "pulse", "dials": ["ink", "angle", "size", "offset", "shape"], "initial": "rest"}]
    })
}

fn modules() -> ModuleSet {
    let mut modules = ModuleSet::new();
    for m in [manifest("tide-wgsl"), manifest("currents-wgsl"), glow("glow", "oklab"), glow("glow-srgb", "srgb")] {
        modules.insert_manifest(&m).expect("module");
    }
    modules
        .insert_manifest(&json!({
            "schema": "render-module/v2",
            "id": "zero",
            "params": [{"id": "z", "type": "number", "min": 0, "max": 1, "step": 0.01, "default": 0}]
        }))
        .expect("zero");
    modules
}

fn document() -> RenderDocument {
    RenderDocument::from_value(&json!({
        "schema": "render-document/v2",
        "id": "frames",
        "nodes": [
            {"id": "fg", "module": "tide-wgsl", "params": {"bands": 12}},
            {"id": "bg", "module": "currents-wgsl", "preset": "cyan-wake"},
            {"id": "glow", "module": "glow"},
            {"id": "flat", "module": "glow-srgb"},
            {"id": "zero", "module": "zero"}
        ],
        "edges": [{"from": {"node": "bg", "port": "out"}, "to": {"node": "fg", "port": "in"}}],
        "output": {"node": "fg", "port": "out"},
        "scenes": [
            {"id": "dawn", "body": {"kind": "overrides",
                "params": {"fg": {"top": "#ffd1dc", "bands": 6}, "bg": {"tilt": 30}, "glow": {"size": 1.0}, "flat": {"ink": "#10ff80"}},
                "states": {"bg": {"water": "calm"}}}},
            {"id": "dusk", "body": {"kind": "overrides", "params": {"bg": {"tilt": 70}, "glow": {"ink": "#10ff80"}}}}
        ],
        "drivers": [
            {"id": "wobble-follows-progress", "driver": "progress", "kind": "scalar",
             "target": {"node": "fg", "param": "wobble"}, "input_range": [0, 1], "output_range": [0.2, 0.8],
             "curve": "linear", "filter": {"filter": "lag", "attack_secs": 0.5, "release_secs": 0.25}}
        ]
    }))
    .expect("document")
}

fn clock(t: f64) -> FrameClock {
    FrameClock {
        transition_secs: t,
        cue_clock: CueClock { mode: CueClockMode::FreeRunning, secs: t },
        ambient_secs: t,
        since_last_input_secs: t,
        calm: false,
    }
}

fn surface() -> Surface {
    Surface { width: 390.0, height: 844.0, backing_scale: 2.0, mm_per_px: Some(0.1) }
}

fn floats(bytes: &[u8]) -> Vec<f32> {
    bytes.chunks_exact(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect()
}

fn std140(node: &str) -> PassSpec {
    PassSpec::live(node, node)
}

fn lt_dials(id: &str, node: &str) -> PassSpec {
    PassSpec { packing: ParamPacking::Float4PerDial, ..PassSpec::live(id, node) }
}

/// A host drawing canonical frames and a host drawing the hot path, given the same controls at
/// the same times.
struct Pair {
    doc: RenderDocument,
    modules: ModuleSet,
    canon: LiveRuntime,
    hot: LiveRuntime,
    plan: FramePlan,
    arena: Vec<u8>,
    frame: u32,
}

impl Pair {
    fn new(passes: &[PassSpec], emitted: &BTreeMap<String, ParamsTable>) -> Self {
        let (doc, modules) = (document(), modules());
        let mut plan = FramePlan::compile(&doc, &modules, passes, emitted, -1.0, 256).expect("compile");
        let (mut canon, mut hot) = (LiveRuntime::new(), LiveRuntime::new());
        canon.evaluate(&doc, &modules, &clock(0.0), &surface());
        plan.prepare(&mut hot, &doc, &modules, &clock(0.0), &surface()).expect("prepare");
        let arena = vec![0u8; plan.arena_len()];
        Self { doc, modules, canon, hot, plan, arena, frame: 0 }
    }

    /// The same control on both runtimes at `t`; the hot path lands what its frames saw end first
    /// and prepares after, as the canonical host evaluates there.
    fn control(&mut self, t: f64, f: impl Fn(&mut LiveRuntime, &RenderDocument, &ModuleSet, &FrameClock)) {
        self.plan.land_ended(&mut self.hot);
        let c = clock(t);
        f(&mut self.canon, &self.doc, &self.modules, &c);
        f(&mut self.hot, &self.doc, &self.modules, &c);
        self.canon.evaluate(&self.doc, &self.modules, &c, &surface());
        self.plan.prepare(&mut self.hot, &self.doc, &self.modules, &c, &surface()).expect("prepare");
    }

    /// One frame both ways: every pass's params, bit for bit.
    fn frame(&mut self, t: f64) -> Vec<PassWrite> {
        let c = clock(t);
        self.canon.evaluate(&self.doc, &self.modules, &c, &surface());
        let writes = self.plan.eval_frame(&self.modules, &c, &surface(), self.frame, &mut self.arena).expect("frame").passes.to_vec();
        self.frame += 1;
        for (layout, write) in self.plan.layouts().zip(&writes) {
            let node = layout.spec.node.as_str();
            let got = floats(&self.arena[write.params.clone()]);
            let want: Vec<f32> = match layout.spec.packing {
                ParamPacking::Std140 => self.canon.packed_floats(node).expect(node).to_vec(),
                ParamPacking::Float4PerDial => self.canon.lt_dials(node).expect(node).as_flattened().to_vec(),
            };
            assert_eq!(got.len(), want.len(), "t {t} pass {}", layout.spec.id);
            for (i, (g, w)) in got.iter().zip(&want).enumerate() {
                assert_eq!(g.to_bits(), w.to_bits(), "t {t} pass {} float {i}: hot {g} canonical {w}", layout.spec.id);
            }
        }
        writes
    }

    fn frames(&mut self, from: f64, to: f64) {
        let mut t = from;
        while t < to {
            self.frame(t);
            t += 1.0 / 30.0;
        }
    }
}

fn tap(node: &'static str) -> impl Fn(&mut LiveRuntime, &RenderDocument, &ModuleSet, &FrameClock) {
    move |rt, doc, modules, c| {
        assert!(rt.trigger_input(doc, modules, node, "tap", c), "{node} takes the tap");
    }
}

fn drive(driver: &'static str, value: f64) -> impl Fn(&mut LiveRuntime, &RenderDocument, &ModuleSet, &FrameClock) {
    move |rt, doc, modules, c| {
        rt.set_driver(doc, modules, driver, value, c).expect(driver);
    }
}

fn scene(id: &'static str) -> impl Fn(&mut LiveRuntime, &RenderDocument, &ModuleSet, &FrameClock) {
    move |rt, doc, modules, c| rt.go_to_scene(doc, modules, id, &SceneTransitionRequest::default(), c).expect(id)
}

#[test]
fn every_frame_matches_the_canonical_evaluator_bit_for_bit() {
    let passes = [
        std140("bg"),
        std140("fg"),
        std140("glow"),
        std140("flat"),
        lt_dials("fg-dials", "fg"),
        lt_dials("glow-dials", "glow"),
        lt_dials("flat-dials", "flat"),
    ];
    let mut pair = Pair::new(&passes, &BTreeMap::new());
    pair.frames(0.0, 0.5);
    // Legacy curves and skin springs start, then are interrupted mid-flight.
    pair.control(0.5, tap("fg"));
    pair.control(0.5, tap("glow"));
    pair.control(0.5, tap("flat"));
    pair.frames(0.5, 0.8);
    pair.control(0.8, tap("glow"));
    pair.control(0.8, tap("flat"));
    pair.control(0.8, tap("fg"));
    pair.frames(0.8, 1.0);
    pair.control(1.0, tap("bg"));
    // A driver set once, then re-aimed so its lag filter moves the base under moving states.
    pair.control(1.2, drive("progress", 0.3));
    pair.frames(1.2, 1.5);
    pair.control(1.5, drive("progress", 0.9));
    pair.control(1.6, drive("scroll", 0.4));
    pair.frames(1.6, 2.0);
    // Scene blends, with a state and the driver moving under them.
    pair.control(2.0, scene("dawn"));
    pair.frames(2.0, 2.3);
    pair.control(2.3, tap("glow"));
    pair.frames(2.3, 2.6);
    pair.control(2.6, drive("progress", 0.1));
    pair.frames(2.6, 4.0);
    pair.control(4.0, scene("dusk"));
    pair.control(4.2, tap("glow"));
    pair.control(4.2, tap("flat"));
    // Through to settlement, and past the 12 s drift loop's turn.
    pair.frames(4.2, 13.0);
}

#[test]
fn oklab_and_srgb_springs_mix_colours_differently() {
    let mut pair = Pair::new(&[std140("glow"), std140("flat")], &BTreeMap::new());
    pair.control(0.0, tap("glow"));
    pair.control(0.0, tap("flat"));
    pair.frame(0.25);
    let layouts: Vec<_> = pair.plan.layouts().cloned().collect();
    let ink = |i: usize| floats(&pair.arena[layouts[i].params.start..layouts[i].params.start + 16]);
    // The same spring, the same ends: OKLab and sRGB meet different colours on the way.
    assert_ne!(ink(0), ink(1));
    // The wrapped angle goes the short way, 350 up through 360 to 10, never down through 180.
    let angle = floats(&pair.arena[layouts[0].params.start + 16..layouts[0].params.start + 20])[0];
    assert!(!(20.0..340.0).contains(&angle), "{angle}");
}

#[test]
fn reflection_is_the_shipped_shaders_params() {
    // The `Params` struct of the shipped tide shader, member by member, at std140 offsets.
    let wgsl = read(&format!("{ASSETS}/compiled/tide-wgsl/shader.wgsl"));
    let body = wgsl.split("struct Params {").nth(1).and_then(|s| s.split('}').next()).expect("struct Params");
    let mut members = Vec::new();
    let mut at = 0usize;
    for line in body.lines().map(str::trim).filter(|l| !l.is_empty()) {
        let (name, ty) = line.trim_end_matches(',').split_once(':').expect("member");
        let (name, ty) = (name.trim(), ty.trim());
        let (size, align) = match ty {
            "f32" => (4, 4),
            "vec2<f32>" => (8, 8),
            "vec4<f32>" => (16, 16),
            other => panic!("member type {other}"),
        };
        at = at.div_ceil(align) * align;
        if !name.starts_with("_pad") {
            members.push((name.to_owned(), ty.to_owned(), at, size));
        }
        at += size;
    }
    let size = at.div_ceil(16) * 16;
    let modules = modules();
    let table = ParamsTable::reflect(&modules.get("tide-wgsl").unwrap().look);
    let reflected: Vec<_> = table.params.iter().map(|p| (p.param.clone(), p.ty.clone(), p.offset, p.size)).collect();
    assert_eq!(reflected, members);
    assert_eq!(table.size, size);
    assert_eq!(table.size, 80);
    assert_eq!(table.packing, "std140");
    table.check("tide-wgsl", &modules.get("tide-wgsl").unwrap().look).expect("reflection fits");
    // It reads back from its JSON.
    assert_eq!(ParamsTable::from_value(&table.to_value()).unwrap(), table);
}

/// A valid std140 table with the params in reverse order.
fn reversed(table: &ParamsTable) -> ParamsTable {
    let mut out = table.clone();
    out.params.reverse();
    let mut at = 0usize;
    for p in &mut out.params {
        let align = if p.size >= 12 { 16 } else { p.size };
        at = at.div_ceil(align) * align;
        p.offset = at;
        at += p.size;
    }
    out.size = at.div_ceil(16) * 16;
    out
}

#[test]
fn params_go_where_the_emitted_layout_puts_them() {
    let modules = modules();
    let look = &modules.get("tide-wgsl").unwrap().look;
    let reflected = ParamsTable::reflect(look);
    let emitted = reversed(&reflected);
    assert_ne!(emitted.params[0].offset, reflected.params.iter().find(|p| p.param == emitted.params[0].param).unwrap().offset);
    emitted.check("tide-wgsl", look).expect("a reversed layout is valid");
    let doc = document();
    let table = BTreeMap::from([("tide-wgsl".to_owned(), emitted.clone())]);
    let mut plan = FramePlan::compile(&doc, &modules, &[std140("fg")], &table, 1.0, 256).expect("compile");
    // A tap moving the lift, drawn canonically and through the plan.
    let (mut canon, mut hot) = (LiveRuntime::new(), LiveRuntime::new());
    for rt in [&mut canon, &mut hot] {
        rt.evaluate(&doc, &modules, &clock(0.0), &surface());
        assert!(rt.trigger_input(&doc, &modules, "fg", "tap", &clock(0.0)));
    }
    canon.evaluate(&doc, &modules, &clock(0.0), &surface());
    plan.prepare(&mut hot, &doc, &modules, &clock(0.0), &surface()).unwrap();
    let mut arena = vec![0u8; plan.arena_len()];
    let block = plan.layouts().next().unwrap().params.clone();
    assert_eq!(block.len(), emitted.size);
    for t in [0.1, 0.45, 0.9, 2.0] {
        plan.eval_frame(&modules, &clock(t), &surface(), 1, &mut arena).unwrap();
        canon.evaluate(&doc, &modules, &clock(t), &surface());
        let canonical = canon.packed_floats("fg").unwrap();
        for slot in &emitted.params {
            let at = reflected.params.iter().find(|p| p.param == slot.param).unwrap();
            let got = floats(&arena[block.start + slot.offset..block.start + slot.offset + slot.size]);
            assert_eq!(got, &canonical[at.offset / 4..(at.offset + at.size) / 4], "t {t} {}", slot.param);
        }
    }
}

#[test]
fn a_layout_that_doesnt_fit_the_params_is_refused_with_the_reason() {
    let modules = modules();
    let look = &modules.get("tide-wgsl").unwrap().look;
    let good = ParamsTable::reflect(look);
    let refused = |table: ParamsTable, why: &str| {
        let e = table.check("tide-wgsl", look).expect_err(why);
        assert!(e.message.contains(why), "{} doesn't say {why}", e.message);
        // The plan refuses it too, before anything else happens.
        let doc = document();
        let emitted = BTreeMap::from([("tide-wgsl".to_owned(), table)]);
        assert!(FramePlan::compile(&doc, &modules, &[std140("fg")], &emitted, 1.0, 256).is_err());
    };
    let with = |f: &dyn Fn(&mut ParamsTable)| {
        let mut t = good.clone();
        f(&mut t);
        t
    };
    refused(with(&|t| t.packing = "float4_per_dial".into()), "not std140");
    refused(with(&|t| t.size = 72), "multiple of 16");
    refused(with(&|t| t.size = 64), "runs past");
    refused(
        with(&|t| {
            t.params.pop();
        }),
        "doesn't place tilt",
    );
    refused(with(&|t| t.params[1].param = "ghost".into()), "places ghost");
    refused(with(&|t| t.params[3].param = "shape".into()), "twice");
    refused(with(&|t| t.params[0].kind = "number".into()), "is a color");
    refused(with(&|t| t.params[3].ty = "vec2<f32>".into()), "takes a f32");
    refused(with(&|t| t.params[1].offset = 4), "aligned to 16");
    refused(with(&|t| t.params[4].offset = 36), "overlap");
    // A layout that doesn't read.
    for bad in [json!([]), json!({"packing": "std140", "size": 16}), json!({"packing": "std140", "size": -1, "params": []})] {
        assert!(ParamsTable::from_value(&bad).is_err(), "{bad}");
    }
}

fn shader_bundle(extra: Value) -> CompiledShaderBundle {
    let mut value = json!({"targets": {"wgsl": "// compiled"}, "entry_points": ["vs_main", "fs_main"]});
    for (k, v) in extra.as_object().unwrap() {
        value[k] = v.clone();
    }
    serde_json::from_value(value).expect("a shader bundle")
}

#[test]
fn emitted_layouts_are_read_from_shader_bundles() {
    let modules = modules();
    let table = ParamsTable::reflect(&modules.get("tide-wgsl").unwrap().look);
    assert_eq!(ParamsTable::from_shader_bundle(&shader_bundle(json!({}))).unwrap(), None);
    assert_eq!(ParamsTable::from_shader_bundle(&shader_bundle(json!({"packed_layout": null}))).unwrap(), None);
    assert_eq!(
        ParamsTable::from_shader_bundle(&shader_bundle(json!({"packed_layout": table.to_value()}))).unwrap(),
        Some(table)
    );
    assert!(ParamsTable::from_shader_bundle(&shader_bundle(json!({"packed_layout": {"size": 16}}))).is_err());

    // The frame layout: the canonical 48 bytes or the legacy 32, at this record's offsets.
    let fields = |n: usize| -> Value {
        FrameRecord::FIELDS[..n].iter().map(|(name, offset)| json!({"name": name, "offset": offset})).collect()
    };
    let frame = |layout: &str, size: usize, n: usize| shader_bundle(json!({"frame_layout": {"layout": layout, "size": size, "fields": fields(n)}}));
    assert_eq!(FrameRecord::emitted_bytes(&frame("canonical", 48, 11)).unwrap(), Some(48));
    assert_eq!(FrameRecord::emitted_bytes(&frame("legacy", 32, 7)).unwrap(), Some(32));
    assert_eq!(FrameRecord::emitted_bytes(&shader_bundle(json!({"frame_layout": null}))).unwrap(), None);
    assert!(FrameRecord::emitted_bytes(&frame("canonical", 32, 11)).is_err());
    assert!(FrameRecord::emitted_bytes(&frame("legacy", 32, 11)).is_err());
    assert!(FrameRecord::emitted_bytes(&frame("wide", 64, 11)).is_err());
    let mut moved = fields(11);
    moved[8]["offset"] = json!(40);
    let moved = shader_bundle(json!({"frame_layout": {"layout": "canonical", "size": 48, "fields": moved}}));
    assert!(FrameRecord::emitted_bytes(&moved).is_err());
}

#[test]
fn the_arena_is_checked_before_a_byte_is_written() {
    let (doc, modules) = (document(), modules());
    let passes = [std140("fg"), std140("bg")];
    let none = BTreeMap::new();
    // The device's arguments.
    assert!(FramePlan::compile(&doc, &modules, &passes, &none, 0.5, 256).is_err());
    for align in [0, 8, 48, 100] {
        assert!(FramePlan::compile(&doc, &modules, &passes, &none, 1.0, align).is_err(), "{align}");
    }
    // An alignment past the address space: refused whole, by checked arithmetic.
    let huge = 1usize << (usize::BITS - 1);
    assert!(FramePlan::compile(&doc, &modules, &passes, &none, 1.0, huge).is_err());
    assert!(FramePlan::check_device(1.0, huge).is_ok());
    // Each record and params block starts on the alignment.
    let mut plan = FramePlan::compile(&doc, &modules, &passes, &none, -1.0, 64).expect("compile");
    let layouts: Vec<_> = plan.layouts().cloned().collect();
    assert_eq!(layouts[0].frame, 0..48);
    assert_eq!(layouts[0].params.start, 64);
    assert_eq!(layouts[0].params.len(), 80);
    assert_eq!(layouts[1].frame.start, 192);
    assert_eq!(layouts[1].params.start, 256);
    assert_eq!(plan.arena_len(), layouts[1].params.end);
    // Not prepared, then too short: nothing written.
    let mut arena = vec![0xAB; plan.arena_len()];
    assert_eq!(plan.eval_frame(&modules, &clock(0.0), &surface(), 0, &mut arena).unwrap_err(), FrameError::Unprepared);
    plan.prepare(&mut LiveRuntime::new(), &doc, &modules, &clock(0.0), &surface()).unwrap();
    let short = plan.arena_len() - 1;
    assert_eq!(
        plan.eval_frame(&modules, &clock(0.0), &surface(), 0, &mut arena[..short]).unwrap_err(),
        FrameError::TooSmall { needed: plan.arena_len(), got: short }
    );
    assert!(arena.iter().all(|b| *b == 0xAB));
    // A module reloaded with other content makes the plan stale.
    let mut reloaded = modules.clone();
    let mut changed = manifest("currents-wgsl");
    changed["params"][0]["default"] = json!(50);
    reloaded.insert_manifest(&changed).unwrap();
    assert_eq!(plan.eval_frame(&reloaded, &clock(0.0), &surface(), 0, &mut arena).unwrap_err(), FrameError::Stale { pass: 1 });
    assert!(arena.iter().all(|b| *b == 0xAB));
    plan.eval_frame(&modules, &clock(0.0), &surface(), 0, &mut arena).unwrap();
}

#[test]
fn the_first_frame_is_dirty_even_when_its_bytes_are_zero() {
    let (doc, modules) = (document(), modules());
    let mut plan = FramePlan::compile(&doc, &modules, &[std140("zero")], &BTreeMap::new(), 1.0, 256).unwrap();
    plan.prepare(&mut LiveRuntime::new(), &doc, &modules, &clock(0.0), &surface()).unwrap();
    let mut arena = vec![0u8; plan.arena_len()];
    let write = plan.eval_frame(&modules, &clock(0.0), &surface(), 0, &mut arena).unwrap().passes[0].clone();
    assert!(arena[write.params.clone()].iter().all(|b| *b == 0));
    assert!(write.params_dirty, "the first frame uploads its params");
    let again = plan.eval_frame(&modules, &clock(0.1), &surface(), 1, &mut arena).unwrap().passes[0].clone();
    assert!(!again.params_dirty, "unchanged params aren't uploaded again");
}

#[test]
fn frame_records_follow_each_pass_scale_and_feedback() {
    let (doc, modules) = (document(), modules());
    let sim = PassSpec {
        output: "field".into(),
        format: PassFormat::Rgba16Float,
        scale: 0.5,
        feedback: Some(FeedbackSpec { on_resize: OnResize::Resample, warmup_frames: 30 }),
        inputs: vec![PassInput { port: FEEDBACK_INPUT.into(), texture_slot: Some(2), from: InputSource::Feedback }],
        ..PassSpec::live("sim", "glow")
    };
    let trail = PassSpec {
        scale: 0.25,
        feedback: Some(FeedbackSpec { on_resize: OnResize::Clear, warmup_frames: 0 }),
        ..PassSpec::live("trail", "zero")
    };
    let paint = PassSpec {
        inputs: vec![
            PassInput { port: "field".into(), texture_slot: Some(2), from: InputSource::Pass { pass: 0, port: "field".into() } },
            PassInput { port: "image".into(), texture_slot: Some(0), from: InputSource::Slot("photo".into()) },
        ],
        ..PassSpec::live("paint", "fg")
    };
    assert_eq!(sim.color_space(), PassColorSpace::Linear);
    assert_eq!(paint.color_space(), PassColorSpace::Srgb);
    let mut plan = FramePlan::compile(&doc, &modules, &[sim, trail, paint], &BTreeMap::new(), -1.0, 256).unwrap();
    plan.prepare(&mut LiveRuntime::new(), &doc, &modules, &clock(0.0), &surface()).unwrap();
    let mut arena = vec![0u8; plan.arena_len()];
    let layouts: Vec<_> = plan.layouts().cloned().collect();
    let record = |arena: &[u8], i: usize| FrameRecord::from_bytes(arena[layouts[i].frame.clone()].try_into().unwrap());

    let mut c = clock(1.5);
    c.since_last_input_secs = 0.25;
    let writes = plan.eval_frame(&modules, &c, &surface(), 0, &mut arena).unwrap().passes.to_vec();
    assert_eq!(writes.iter().map(|w| w.pixels).collect::<Vec<_>>(), [[390, 844], [195, 422], [780, 1688]]);
    let (sim, trail, paint) = (record(&arena, 0), record(&arena, 1), record(&arena, 2));
    assert_eq!(paint.resolution, [780.0, 1688.0]);
    assert_eq!(sim.resolution, [390.0, 844.0]);
    // Millimetres per pass pixel: a half-scale pixel covers twice the paper.
    assert_eq!((paint.mm_per_px, sim.mm_per_px, trail.mm_per_px), (0.1, 0.2, 0.4));
    assert_eq!(paint.backing_scale, 2.0);
    assert_eq!(paint.aspect, (780.0f64 / 1688.0) as f32);
    assert_eq!((paint.ambient_secs, paint.cue_secs, paint.transition_secs, paint.calm), (1.5, 0.25, 0.0, 0.0));
    assert_eq!((paint.y_sign, paint.frame_index), (-1.0, 0));
    // Frame 0 starts every feedback pass from clear; a pass without feedback has none.
    assert_eq!(writes[0].feedback.map(|f| (f.clear, f.resample, f.warmup_frames)), Some((true, false, 30)));
    assert_eq!(writes[1].feedback.map(|f| (f.clear, f.resample)), Some((true, false)));
    assert_eq!(writes[2].feedback, None);

    let writes = plan.eval_frame(&modules, &clock(1.6), &surface(), 1, &mut arena).unwrap().passes.to_vec();
    assert_eq!(writes[0].feedback.map(|f| (f.clear, f.resample)), Some((false, false)));
    assert_eq!(record(&arena, 2).frame_index, 1);
    // A resize: the resampling pass keeps its history at the new size, the clearing one clears.
    let bigger = Surface { width: 400.0, ..surface() };
    let writes = plan.eval_frame(&modules, &clock(1.7), &bigger, 2, &mut arena).unwrap().passes.to_vec();
    assert_eq!(writes[0].pixels, [400, 844]);
    assert_eq!(writes[0].feedback.map(|f| (f.clear, f.resample)), Some((false, true)));
    assert_eq!(writes[1].feedback.map(|f| (f.clear, f.resample)), Some((true, false)));
    let writes = plan.eval_frame(&modules, &clock(1.8), &bigger, 3, &mut arena).unwrap().passes.to_vec();
    assert_eq!(writes[0].feedback.map(|f| (f.clear, f.resample)), Some((false, false)));
    // A seek is a cut: every feedback pass starts again from clear.
    plan.restart_feedback();
    let writes = plan.eval_frame(&modules, &clock(0.5), &bigger, 4, &mut arena).unwrap().passes.to_vec();
    assert_eq!(writes[0].feedback.map(|f| (f.clear, f.resample)), Some((true, false)));
    // Calm holds the clocks the host gives and says so.
    let mut calm = clock(2.0);
    calm.calm = true;
    plan.eval_frame(&modules, &calm, &bigger, 5, &mut arena).unwrap();
    assert_eq!(record(&arena, 2).calm, 1.0);
    // Sampling: the paint pass reads the half-scale field drawn before it and a slot.
    assert_eq!(layouts[2].spec.inputs[0].from, InputSource::Pass { pass: 0, port: "field".into() });
    assert_eq!(layouts[0].spec.inputs[0].from, InputSource::Feedback);
}

#[test]
fn a_pass_samples_only_what_is_drawn_before_it() {
    let (doc, modules) = (document(), modules());
    let none = BTreeMap::new();
    let reads = |pass: usize, port: &str| PassSpec {
        inputs: vec![PassInput { port: "in".into(), texture_slot: None, from: InputSource::Pass { pass, port: port.into() } }],
        ..PassSpec::live("b", "fg")
    };
    let a = PassSpec::live("a", "bg");
    assert!(FramePlan::compile(&doc, &modules, &[a.clone(), reads(0, "out")], &none, 1.0, 256).is_ok());
    // Itself, a later pass, a port the pass doesn't draw.
    let e = FramePlan::compile(&doc, &modules, &[a.clone(), reads(1, "out")], &none, 1.0, 256).unwrap_err();
    assert!(e.message.contains("isn't drawn before it"), "{}", e.message);
    assert!(FramePlan::compile(&doc, &modules, &[reads(1, "out"), a.clone()], &none, 1.0, 256).is_err());
    let e = FramePlan::compile(&doc, &modules, &[a.clone(), reads(0, "field")], &none, 1.0, 256).unwrap_err();
    assert!(e.message.contains("draws out"), "{}", e.message);
    // Its last frame only with feedback; no input or texture slot twice.
    let prev = PassInput { port: FEEDBACK_INPUT.into(), texture_slot: Some(2), from: InputSource::Feedback };
    let no_feedback = PassSpec { inputs: vec![prev.clone()], ..PassSpec::live("c", "fg") };
    assert!(FramePlan::compile(&doc, &modules, &[no_feedback], &none, 1.0, 256).is_err());
    let feedback = Some(FeedbackSpec::default());
    let once = PassSpec { inputs: vec![prev.clone()], feedback, ..PassSpec::live("c", "fg") };
    assert!(FramePlan::compile(&doc, &modules, std::slice::from_ref(&once), &none, 1.0, 256).is_ok());
    let slot_twice = PassSpec { inputs: vec![prev.clone(), PassInput { port: "other".into(), ..prev.clone() }], ..once.clone() };
    let e = FramePlan::compile(&doc, &modules, &[slot_twice], &none, 1.0, 256).unwrap_err();
    assert!(e.message.contains("texture slot 2"), "{}", e.message);
    let port_twice = PassSpec { inputs: vec![prev.clone(), PassInput { texture_slot: None, ..prev.clone() }], ..once };
    let e = FramePlan::compile(&doc, &modules, &[port_twice], &none, 1.0, 256).unwrap_err();
    assert!(e.message.contains("two inputs called prev"), "{}", e.message);
    // Pass ids, scales and nodes.
    assert!(FramePlan::compile(&doc, &modules, &[a.clone(), a.clone()], &none, 1.0, 256).is_err());
    assert!(FramePlan::compile(&doc, &modules, &[PassSpec { scale: 0.3, ..a.clone() }], &none, 1.0, 256).is_err());
    assert!(FramePlan::compile(&doc, &modules, &[PassSpec::live("x", "nowhere")], &none, 1.0, 256).is_err());
}

#[test]
fn frame_records_have_the_canonical_bytes() {
    let r = FrameRecord {
        resolution: [780.0, 1688.0],
        backing_scale: 2.0,
        mm_per_px: 0.1,
        ambient_secs: 3.5,
        cue_secs: 0.25,
        transition_secs: 0.125,
        calm: 1.0,
        aspect: 0.5,
        y_sign: -1.0,
        frame_index: 0x0102_0304,
    };
    let bytes = r.to_bytes();
    assert_eq!(bytes.len(), FRAME_RECORD_BYTES);
    let f = |at: usize| f32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
    assert_eq!((f(0), f(4)), (780.0, 1688.0));
    // Each float field at the offset the frame layout lists for it.
    let wants = [2.0, 0.1, 3.5, 0.25, 0.125, 1.0, 0.5, -1.0];
    for ((name, offset), want) in FrameRecord::FIELDS[1..9].iter().zip(wants) {
        assert_eq!(f(*offset), want, "{name}");
    }
    assert_eq!(&bytes[40..44], &[4, 3, 2, 1]);
    assert_eq!(&bytes[44..48], &[0, 0, 0, 0]);
    assert_eq!(FrameRecord::from_bytes(&bytes), r);
}

#[test]
fn the_host_clock_holds_while_calm_and_warmup_steps_at_a_sixtieth() {
    let mut c = ClockState::default();
    c.step(0.5, false);
    c.step(0.25, true);
    c.step(f64::NAN, false);
    c.step(-1.0, false);
    assert_eq!((c.ambient_secs, c.frame_index), (0.5, 4));
    c.frame_index = u32::MAX;
    c.step(0.1, false);
    assert_eq!(c.frame_index, 0);
    let times: Vec<f64> = warmup_times(2.0, 3).collect();
    assert_eq!(times, [2.0 - 3.0 * WARMUP_DT, 2.0 - 2.0 * WARMUP_DT, 2.0 - WARMUP_DT]);
    assert_eq!(warmup_times(2.0, 0).count(), 0);
}
