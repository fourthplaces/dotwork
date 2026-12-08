//! The runtime's contracts with its hosts, over the shipped tide and currents render modules:
//! - dotwork-schema's typed documents, studio documents, manifests, bundles and sequences evaluate
//!   exactly like their raw JSON;
//! - a hot-reloaded module restarts only the nodes that run it, deterministically, and identical
//!   content (even in a rebuilt `ModuleSet`) restarts nothing;
//! - the per-node packed-uniform cache holds what a host packs from the pass values, in buffers that
//!   are refilled in place;
//! - cameras blend along the shorter arc through every wrap, ties and whole turns included;
//! - an interrupted spring keeps the component of its velocity along the new motion;
//! - a scene transition starting now shows its frozen values with the live layer states;
//! - a frame depends on its clock, not on how many frames came before it.

use std::fs;

use dotwork_runtime::eval::plan::{CueClock, CueClockMode, SceneTransitionRequest};
use dotwork_runtime::eval::value::same;
use dotwork_runtime::eval::{
    pack_lt_dials, pack_wgsl_params, Curve, FrameClock, LiveRuntime, ModuleSet, RenderDocument, RenderPlan,
    SequenceItem, Surface,
};
use serde_json::{json, Map, Value};

const MODULES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../render-host/assets/modules");

fn manifest_text(id: &str) -> String {
    let path = format!("{MODULES}/{id}/module.json");
    fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {path}: {e}"))
}

fn manifest(id: &str) -> Value {
    serde_json::from_str(&manifest_text(id)).unwrap_or_else(|e| panic!("{id}: {e}"))
}

fn modules() -> ModuleSet {
    let mut modules = ModuleSet::new();
    for id in ["tide-wgsl", "currents-wgsl"] {
        assert_eq!(modules.insert_manifest(&manifest(id)).expect(id), id);
    }
    modules
}

/// tide (fg) over currents (bg), as in tests/plan.rs, with the `output` a typed document requires.
fn document_json() -> Value {
    json!({
        "schema": "render-document/v2",
        "id": "doc",
        "revision": 7,
        "nodes": [
            {"id": "fg", "module": "tide-wgsl", "params": {"bands": 12}},
            {"id": "bg", "module": "currents-wgsl", "preset": "cyan-wake"}
        ],
        "edges": [{"from": {"node": "bg", "port": "out"}, "to": {"node": "fg", "port": "in"}}],
        "output": {"node": "fg", "port": "out"},
        "scenes": [
            {"id": "dawn", "label": "Dawn", "body": {"kind": "overrides",
                "params": {"fg": {"top": "#ffd1dc", "bands": 6}, "bg": {"tilt": 30}},
                "states": {"bg": {"water": "calm"}}}},
            {"id": "dusk", "label": "Dusk", "body": {"kind": "overrides", "params": {"bg": {"tilt": 70}}}}
        ],
        "cues": [
            {"id": "lift", "label": "Lift", "action": {"action": "trigger_input", "node": "fg", "input": "tap"}},
            {"id": "halfway", "at_progress": 0.5, "crossing": "forward", "action": {"action": "go_to_scene", "scene": "dusk"}}
        ],
        "drivers": [
            {"id": "wobble-follows-progress", "driver": "progress", "kind": "scalar",
             "target": {"node": "fg", "param": "wobble"}, "input_range": [0, 1], "output_range": [0.2, 0.8],
             "curve": "linear", "filter": {"filter": "lag", "attack_secs": 0.5, "release_secs": 0.25}}
        ]
    })
}

fn document() -> RenderDocument {
    RenderDocument::from_value(&document_json()).expect("document")
}

fn paused(t: f64) -> FrameClock {
    FrameClock {
        transition_secs: t,
        cue_clock: CueClock { mode: CueClockMode::Paused, secs: 0.0 },
        ambient_secs: t,
        since_last_input_secs: 0.0,
        calm: false,
    }
}

fn surface() -> Surface {
    Surface { width: 390.0, height: 844.0, backing_scale: 2.0, mm_per_px: None }
}

fn linear() -> SceneTransitionRequest {
    SceneTransitionRequest { duration_secs: 1.0, curve: Curve::Linear, mode: "auto".to_owned() }
}

fn value<'a>(plan: &'a RenderPlan, node: &str, param: &str) -> &'a Value {
    plan.pass(node)
        .unwrap_or_else(|| panic!("no pass {node}"))
        .value(param)
        .unwrap_or_else(|| panic!("{node} has no {param}"))
}

fn num(plan: &RenderPlan, node: &str, param: &str) -> f64 {
    value(plan, node, param).as_f64().unwrap_or_else(|| panic!("{node}.{param} is not a number"))
}

fn state<'a>(plan: &'a RenderPlan, node: &str, layer: &str) -> Option<&'a str> {
    plan.pass(node).and_then(|p| p.layers.get(layer)).and_then(|l| l.state.as_deref())
}

fn lanes<'a>(plan: &'a RenderPlan, node: &str, param: &str) -> &'a [f32] {
    let pass = plan.pass(node).unwrap_or_else(|| panic!("no pass {node}"));
    let field = pass.packed.layout.iter().find(|f| f.param == param).unwrap_or_else(|| panic!("no lane {param}"));
    &pass.packed.floats[field.offset..field.offset + field.width]
}

fn assert_same_plan(a: &RenderPlan, b: &RenderPlan, what: &str) {
    let (a, b) = (a.to_value(), b.to_value());
    assert!(same(&a, &b), "{what}:\n{a}\n!=\n{b}");
}

// MARK: - Typed schema

#[test]
fn typed_schema_values_evaluate_like_their_raw_json() {
    // Manifests, decoded by dotwork-schema from their files.
    let mut typed_modules = ModuleSet::new();
    for id in ["tide-wgsl", "currents-wgsl"] {
        let typed = dotwork_runtime::schema::ModuleManifest::from_json(&manifest_text(id)).expect(id);
        assert_eq!(typed_modules.insert_module(&typed).expect(id), id);
    }
    let raw_modules = modules();
    // Numbers the schema keeps as f64 (a sweet range's ends, a param's min and max) come back as the
    // integers the file wrote, so hosts get the same JSON either way.
    for id in ["tide-wgsl", "currents-wgsl"] {
        let (typed, raw) = (typed_modules.get(id).expect(id), raw_modules.get(id).expect(id));
        let dials = |m: &dotwork_runtime::eval::Module| {
            m.look.dials.iter().map(|d| (d.id.clone(), d.default.clone(), d.sweet.clone(), d.min, d.max)).collect::<Vec<_>>()
        };
        assert_eq!(dials(typed), dials(raw), "{id}");
    }
    let bands = typed_modules.get("tide-wgsl").and_then(|m| m.look.dial("bands")).expect("bands");
    assert_eq!(serde_json::to_string(&bands.sweet).expect("sweet"), "[6,14]");

    // A typed render-document/v2 reads into the same runtime document.
    let typed_doc: dotwork_runtime::schema::RenderDocument = serde_json::from_value(document_json()).expect("typed document");
    let doc = RenderDocument::from_schema(&typed_doc).expect("from schema");
    assert_eq!(doc, document());

    let mut typed_rt = LiveRuntime::new();
    let mut raw_rt = LiveRuntime::new();
    for t in [0.0, 1.5, 3.0] {
        let clock = FrameClock::running(t);
        let a = typed_rt.evaluate(&doc, &typed_modules, &clock, &surface());
        let b = raw_rt.evaluate(&doc, &raw_modules, &clock, &surface());
        assert_same_plan(&a, &b, &format!("t={t}"));
    }
    for (rt, modules) in [(&mut typed_rt, &typed_modules), (&mut raw_rt, &raw_modules)] {
        rt.go_to_scene(&doc, modules, "dawn", &linear(), &FrameClock::running(3.0)).expect("dawn");
    }
    let a = typed_rt.evaluate(&doc, &typed_modules, &FrameClock::running(3.5), &surface());
    let b = raw_rt.evaluate(&doc, &raw_modules, &FrameClock::running(3.5), &surface());
    assert!(a.transition.is_some());
    assert_same_plan(&a, &b, "mid-transition");

    // A typed studio document: its published document, revision and locks.
    let studio: dotwork_runtime::schema::StudioDocument = serde_json::from_value(json!({
        "revision": 9,
        "published": document_json(),
        "locked_params": [{"node": "fg", "param": "top"}]
    }))
    .expect("typed studio document");
    let read = RenderDocument::from_studio(&studio).expect("studio");
    assert_eq!(read.revision, 9);
    assert_eq!(read.locked, vec![("fg".to_owned(), "top".to_owned())]);
    assert_eq!(read.nodes, doc.nodes);

    // A typed render-bundle/v2 carries its own modules.
    let bundle: dotwork_runtime::schema::PublishedBundle = serde_json::from_value(json!({
        "schema": "render-bundle/v2",
        "document": document_json(),
        "modules": {"tide-wgsl": manifest("tide-wgsl"), "currents-wgsl": manifest("currents-wgsl")}
    }))
    .expect("typed bundle");
    let bundle_modules = ModuleSet::from_bundle(&bundle).expect("bundle modules");
    let bundle_doc = RenderDocument::from_schema(&bundle.document).expect("bundle document");
    let mut bundle_rt = LiveRuntime::new();
    let mut raw_rt = LiveRuntime::new();
    let a = bundle_rt.evaluate(&bundle_doc, &bundle_modules, &FrameClock::running(3.0), &surface());
    let b = raw_rt.evaluate(&doc, &raw_modules, &FrameClock::running(3.0), &surface());
    assert_same_plan(&a, &b, "bundle");

    // Typed sequence items.
    let item = json!({
        "canvas_id": "a",
        "hold_secs": 2,
        "transition_out": {"duration_secs": 1, "mode": "cross_dissolve", "curve": "snappy"},
        "parts": [{"id": "intro", "label": "Intro", "at_fraction": 0.25}]
    });
    let typed_item: dotwork_runtime::schema::SequenceItem = serde_json::from_value(item.clone()).expect("typed item");
    assert_eq!(SequenceItem::from_schema(&typed_item).expect("typed"), SequenceItem::from_value(&item).expect("raw"));
    let sequence: dotwork_runtime::schema::ProjectSequence =
        serde_json::from_value(json!({"items": [item.clone(), item]})).expect("typed sequence");
    assert_eq!(SequenceItem::list_from_schema(&sequence).expect("sequence").len(), 2);
}

// MARK: - Hot reload

/// tide with one more param, a colour, which takes a new uniform row.
fn changed_tide() -> Value {
    let mut changed = manifest("tide-wgsl");
    changed["params"]
        .as_array_mut()
        .expect("params")
        .push(json!({"id": "glow", "type": "color", "default": "#336699"}));
    changed
}

#[test]
fn a_reloaded_module_restarts_only_the_nodes_that_run_it() {
    let doc = document();
    let mut modules = modules();
    let mut runtime = LiveRuntime::new();
    runtime.evaluate(&doc, &modules, &FrameClock::running(0.0), &surface());
    assert!(runtime.trigger_input(&doc, &modules, "fg", "tap", &FrameClock::running(1.0)));
    assert!(runtime.trigger_input(&doc, &modules, "bg", "tap", &FrameClock::running(1.0)));
    let plan = runtime.evaluate(&doc, &modules, &FrameClock::running(3.0), &surface());
    assert_eq!(state(&plan, "fg", "motion"), Some("raised"));
    assert_eq!(num(&plan, "fg", "lift"), 1.0);
    assert_eq!(state(&plan, "bg", "water"), Some("calm"));

    // The same content again is the same module: nothing restarts.
    let original = modules.fingerprint("tide-wgsl").expect("tide");
    modules.insert_manifest(&manifest("tide-wgsl")).expect("same tide");
    assert_eq!(modules.fingerprint("tide-wgsl"), Some(original));
    let plan = runtime.evaluate(&doc, &modules, &FrameClock::running(3.5), &surface());
    assert_eq!(state(&plan, "fg", "motion"), Some("raised"), "an identical reload keeps fg's states");

    // A changed manifest under the same id: fg's states start over from the new module; bg runs on.
    modules.insert_manifest(&changed_tide()).expect("changed tide");
    assert_ne!(modules.fingerprint("tide-wgsl"), Some(original));
    let plan = runtime.evaluate(&doc, &modules, &FrameClock::running(4.0), &surface());
    assert_eq!(state(&plan, "fg", "motion"), Some("calm"), "fg starts over");
    assert_eq!(num(&plan, "fg", "lift"), 0.0);
    assert_eq!(value(&plan, "fg", "glow"), &json!("#336699"));
    assert_eq!(plan.pass("fg").expect("fg").packed.floats.len(), 24, "the colour took a new row");
    assert_eq!(state(&plan, "bg", "water"), Some("calm"), "bg kept its state");

    // Deterministic: a fresh runtime on a set built from the changed manifest draws fg the same.
    let mut rebuilt = ModuleSet::new();
    rebuilt.insert_manifest(&changed_tide()).expect("tide");
    rebuilt.insert_manifest(&manifest("currents-wgsl")).expect("currents");
    assert_eq!(rebuilt.fingerprint("tide-wgsl"), modules.fingerprint("tide-wgsl"));
    let mut fresh = LiveRuntime::new();
    let again = fresh.evaluate(&doc, &rebuilt, &FrameClock::running(4.0), &surface());
    assert_eq!(plan.pass("fg"), again.pass("fg"));

    // Switching to the rebuilt set, whose content is the same, restarts nothing.
    assert!(runtime.trigger_input(&doc, &modules, "fg", "tap", &FrameClock::running(4.0)));
    let plan = runtime.evaluate(&doc, &rebuilt, &FrameClock::running(4.5), &surface());
    assert_eq!(state(&plan, "fg", "motion"), Some("raised"));
}

#[test]
fn a_reload_mid_transition_lands_that_node_and_blends_the_rest() {
    let doc = document();
    let mut modules = modules();
    let mut runtime = LiveRuntime::new();
    runtime.evaluate(&doc, &modules, &paused(0.0), &surface());
    runtime.go_to_scene(&doc, &modules, "dawn", &linear(), &paused(0.0)).expect("dawn");
    modules.insert_manifest(&changed_tide()).expect("reload");

    let plan = runtime.evaluate(&doc, &modules, &paused(0.5), &surface());
    let transition = plan.transition.as_ref().expect("bg is still moving");
    assert!(transition.from_passes.iter().all(|p| p.node_id != "fg"), "fg left the transition");
    assert_eq!(num(&plan, "fg", "bands"), 6.0, "fg shows the scene at once");
    assert_eq!(plan.pass("fg").expect("fg").packed.floats.len(), 24);
    assert_eq!(num(&plan, "bg", "tilt"), 38.5, "bg blends on");
}

// MARK: - Packed cache

/// The cache holds the frame's packed floats, and its FlatDials are what a host packs from the values.
/// On a frame with no transition the floats are also exactly what a host packs from the values
/// (mid-transition they are blended lane by lane instead).
fn check_cache(runtime: &LiveRuntime, plan: &RenderPlan, modules: &ModuleSet) {
    for pass in &plan.passes {
        let node = pass.node_id.as_str();
        let look = &modules.get(&pass.module_id).expect("module").look;
        let values: Map<String, Value> = pass.values.iter().map(|p| (p.id.clone(), p.value.clone())).collect();
        assert_eq!(runtime.packed_floats(node), Some(pass.packed.floats.as_slice()), "{node}");
        let rows = runtime.packed_rows(node).expect("rows");
        assert_eq!(rows.len() * 4, pass.packed.floats.len());
        assert_eq!(rows.as_flattened(), pass.packed.floats.as_slice());
        assert_eq!(runtime.lt_dials(node), Some(pack_lt_dials(&values, &look.dials).as_slice()), "{node}");
        if plan.transition.is_none() {
            assert_eq!(pass.packed.floats, pack_wgsl_params(&values, &look.dials).floats, "{node}");
        }
    }
}

#[test]
fn the_packed_cache_is_what_a_host_packs_and_is_refilled_in_place() {
    let doc = document();
    let mut modules = modules();
    let mut runtime = LiveRuntime::new();
    assert!(runtime.packed_rows("fg").is_none(), "nothing before the first frame");

    let plan = runtime.evaluate(&doc, &modules, &FrameClock::running(0.5), &surface());
    check_cache(&runtime, &plan, &modules);
    let fg_rows = runtime.packed_rows("fg").expect("fg").as_ptr();
    let bg_dials = runtime.lt_dials("bg").expect("bg").as_ptr();
    assert_eq!(runtime.packed_rows("fg").map(<[[f32; 4]]>::len), Some(5));

    runtime.go_to_scene(&doc, &modules, "dawn", &linear(), &FrameClock::running(1.0)).expect("dawn");
    for t in [1.25, 1.5, 1.75, 2.5, 3.0] {
        let plan = runtime.evaluate(&doc, &modules, &FrameClock::running(t), &surface());
        check_cache(&runtime, &plan, &modules);
    }
    assert_eq!(runtime.packed_rows("fg").expect("fg").as_ptr(), fg_rows, "the same buffer, refilled in place");
    assert_eq!(runtime.lt_dials("bg").expect("bg").as_ptr(), bg_dials);

    // Copying into a host buffer.
    let floats = runtime.packed_floats("fg").expect("fg").to_vec();
    let mut buffer = [0.0f32; 32];
    assert_eq!(runtime.write_packed("fg", &mut buffer), Some(20));
    assert_eq!(&buffer[..20], floats.as_slice());
    let mut short = [0.0f32; 8];
    assert_eq!(runtime.write_packed("fg", &mut short), Some(20), "the full size, so the host can grow its buffer");
    assert_eq!(&short[..], &floats[..8]);
    assert_eq!(runtime.write_packed("nobody", &mut short), None);

    // A node that stops drawing leaves the cache.
    modules.remove("tide-wgsl");
    let plan = runtime.evaluate(&doc, &modules, &FrameClock::running(3.5), &surface());
    assert!(plan.pass("fg").is_none());
    assert!(runtime.packed_rows("fg").is_none() && runtime.lt_dials("fg").is_none());
    assert!(runtime.packed_rows("bg").is_some());
}

// MARK: - Cameras

fn cam(yaw: f64, pitch: f64) -> Value {
    json!({"yaw_deg": yaw, "pitch_deg": pitch, "distance": 4, "fov_deg": 40, "target": [0, 0, 0]})
}

/// One camera node starting at `from`, with scenes `there` (`to`) and `back` (`from`).
fn orbit(from: &Value, to: &Value) -> (ModuleSet, RenderDocument) {
    let mut modules = ModuleSet::new();
    modules
        .insert_manifest(&json!({
            "schema": "render-module/v2",
            "id": "orbit",
            "params": [{"id": "cam", "type": "camera3d", "default": from}]
        }))
        .expect("orbit");
    let doc = RenderDocument::from_value(&json!({
        "nodes": [{"id": "view", "module": "orbit"}],
        "scenes": [
            {"id": "there", "body": {"kind": "overrides", "params": {"view": {"cam": to}}}},
            {"id": "back", "body": {"kind": "overrides", "params": {"view": {"cam": from}}}}
        ]
    }))
    .expect("doc");
    (modules, doc)
}

fn field(plan: &RenderPlan, name: &str) -> f64 {
    value(plan, "view", "cam")[name].as_f64().unwrap_or_else(|| panic!("no {name}"))
}

#[test]
fn cameras_take_the_shorter_arc_through_every_wrap() {
    // (from yaw, from pitch) -> (to yaw, to pitch), and (yaw, pitch) a quarter and half of the way.
    let cases = [
        ((350.0, 0.0), (10.0, 0.0), (355.0, 0.0), (360.0, 0.0)),
        ((10.0, 0.0), (350.0, 0.0), (5.0, 0.0), (0.0, 0.0)),
        ((-179.0, 0.0), (179.0, 0.0), (-179.5, 0.0), (-180.0, 0.0)),
        // Whole turns don't count: 730 is 10, and 20 is 10 further on.
        ((730.0, 0.0), (20.0, 0.0), (732.5, 0.0), (735.0, 0.0)),
        // Pitch wraps the same way: -170 is 20 on from 170, through 180.
        ((0.0, 170.0), (0.0, -170.0), (0.0, 175.0), (0.0, 180.0)),
        ((0.0, 80.0), (0.0, -80.0), (0.0, 40.0), (0.0, 0.0)),
        // A half turn either way is a tie, settled the positive way.
        ((0.0, 0.0), (180.0, 0.0), (45.0, 0.0), (90.0, 0.0)),
        ((0.0, 0.0), (-180.0, 0.0), (45.0, 0.0), (90.0, 0.0)),
    ];
    for ((fy, fp), (ty, tp), quarter, half) in cases {
        let (modules, doc) = orbit(&cam(fy, fp), &cam(ty, tp));
        let mut runtime = LiveRuntime::new();
        runtime.go_to_scene(&doc, &modules, "there", &linear(), &paused(0.0)).expect("there");
        for (t, (yaw, pitch)) in [(0.25, quarter), (0.5, half)] {
            let plan = runtime.evaluate(&doc, &modules, &paused(t), &surface());
            let what = format!("({fy}, {fp}) -> ({ty}, {tp}) at {t}");
            assert_eq!((field(&plan, "yaw_deg"), field(&plan, "pitch_deg")), (yaw, pitch), "{what}");
            let packed = lanes(&plan, "view", "cam");
            assert_eq!((packed[0], packed[1]), (yaw as f32, pitch as f32), "{what}: packed lanes");
        }
        let landed = runtime.evaluate(&doc, &modules, &paused(1.0), &surface());
        assert_eq!((field(&landed, "yaw_deg"), field(&landed, "pitch_deg")), (ty, tp), "lands on the scene's own angles");
    }

    // Distance, lens and target move linearly, in values and packed lanes alike.
    let to = json!({"yaw_deg": 0, "pitch_deg": 0, "distance": 8, "fov_deg": 60, "target": [2, -2, 4]});
    let (modules, doc) = orbit(&cam(0.0, 0.0), &to);
    let mut runtime = LiveRuntime::new();
    runtime.go_to_scene(&doc, &modules, "there", &linear(), &paused(0.0)).expect("there");
    let plan = runtime.evaluate(&doc, &modules, &paused(0.5), &surface());
    assert_eq!((field(&plan, "distance"), field(&plan, "fov_deg")), (6.0, 50.0));
    assert_eq!(value(&plan, "view", "cam")["target"], json!([1, -1, 2]));
    assert_eq!(lanes(&plan, "view", "cam"), &[0.0f32, 0.0, 6.0, 50.0, 1.0, -1.0, 2.0, 0.0]);
}

#[test]
fn a_camera_turned_back_mid_flight_never_spins_the_long_way() {
    let (modules, doc) = orbit(&cam(170.0, 0.0), &cam(-170.0, 0.0));
    let mut runtime = LiveRuntime::new();
    let spring = SceneTransitionRequest { duration_secs: 1.0, ..SceneTransitionRequest::default() };
    runtime.go_to_scene(&doc, &modules, "there", &spring, &paused(0.0)).expect("there");
    let at = field(&runtime.evaluate(&doc, &modules, &paused(0.3), &surface()), "yaw_deg");
    assert!(at > 170.0 && at < 190.0, "heading through 180: {at}");

    // Back to 170 with the forward velocity carried: it may drift on a little, then comes back.
    runtime.go_to_scene(&doc, &modules, "back", &spring, &paused(0.3)).expect("back");
    let mut previous = at;
    for step in 0..=60 {
        let t = 0.3 + f64::from(step) * 0.05;
        let plan = runtime.evaluate(&doc, &modules, &paused(t), &surface());
        let yaw = field(&plan, "yaw_deg");
        assert!((165.0..195.0).contains(&yaw), "t={t}: {yaw} stays on the short side");
        assert!((yaw - previous).abs() < 10.0, "t={t}: no jump from {previous} to {yaw}");
        // Lanes blend from the frozen frame's f32 lanes and values from its f64 values (see
        // `blend_passes`), so after an interruption they agree to f32 precision, not bit for bit.
        let lane = f64::from(lanes(&plan, "view", "cam")[0]);
        assert!((lane - yaw).abs() < 1e-3, "t={t}: packed yaw {lane} follows {yaw}");
        previous = yaw;
    }
    assert_eq!(previous, 170.0, "landed");
}

// MARK: - Interrupted springs

fn pair() -> (ModuleSet, RenderDocument) {
    let mut modules = ModuleSet::new();
    modules
        .insert_manifest(&json!({
            "schema": "render-module/v2",
            "id": "pair",
            "params": [
                {"id": "x", "type": "number", "min": 0, "max": 1, "default": 0},
                {"id": "y", "type": "number", "min": 0, "max": 1, "default": 0}
            ]
        }))
        .expect("pair");
    let doc = RenderDocument::from_value(&json!({
        "nodes": [{"id": "n", "module": "pair"}],
        "scenes": [
            {"id": "right", "body": {"kind": "overrides", "params": {"n": {"x": 1, "y": 0}}}},
            {"id": "corner", "body": {"kind": "overrides", "params": {"n": {"x": 1, "y": 1}}}}
        ]
    }))
    .expect("doc");
    (modules, doc)
}

fn xy(runtime: &mut LiveRuntime, modules: &ModuleSet, doc: &RenderDocument, t: f64) -> (f64, f64) {
    let plan = runtime.evaluate(doc, modules, &paused(t), &surface());
    (num(&plan, "n", "x"), num(&plan, "n", "y"))
}

#[test]
fn an_interrupted_spring_keeps_its_velocity_along_the_new_direction() {
    let (modules, doc) = pair();
    let spring = SceneTransitionRequest { duration_secs: 1.0, ..SceneTransitionRequest::default() };
    let mut runtime = LiveRuntime::new();
    runtime.go_to_scene(&doc, &modules, "right", &spring, &paused(0.0)).expect("right");

    let h = 1e-6;
    let t = 0.3;
    let before = xy(&mut runtime, &modules, &doc, t - h);
    let at = xy(&mut runtime, &modules, &doc, t);
    let v_before = ((at.0 - before.0) / h, (at.1 - before.1) / h);
    assert!(v_before.0 > 0.5 && v_before.1.abs() < 1e-9, "moving right: {v_before:?}");

    // The new target is off the old line: the new motion runs straight at it, carrying the old
    // velocity's component along that direction.
    runtime.go_to_scene(&doc, &modules, "corner", &spring, &paused(t)).expect("corner");
    assert_eq!(xy(&mut runtime, &modules, &doc, t), at, "no jump at the interruption");
    let after = xy(&mut runtime, &modules, &doc, t + h);
    let v_after = ((after.0 - at.0) / h, (after.1 - at.1) / h);
    let d = (1.0 - at.0, 1.0 - at.1);
    let along = |v: (f64, f64)| v.0 * d.0 + v.1 * d.1;
    assert!(
        (along(v_after) - along(v_before)).abs() <= 1e-3 * along(v_before).abs(),
        "the component along the new direction carries: {v_before:?} -> {v_after:?} (d = {d:?})"
    );
    let cross = v_after.0 * d.1 - v_after.1 * d.0;
    let scale = (v_after.0.hypot(v_after.1)) * d.0.hypot(d.1);
    assert!(cross.abs() <= 1e-3 * scale, "and points straight at the target: {v_after:?} vs {d:?}");

    let landed = xy(&mut runtime, &modules, &doc, 10.0);
    assert_eq!(landed, (1.0, 1.0));
}

#[test]
fn a_spring_started_from_rest_starts_still() {
    let (modules, doc) = pair();
    let spring = SceneTransitionRequest { duration_secs: 1.0, ..SceneTransitionRequest::default() };
    let mut runtime = LiveRuntime::new();
    runtime.go_to_scene(&doc, &modules, "right", &spring, &paused(0.0)).expect("right");
    assert_eq!(xy(&mut runtime, &modules, &doc, 10.0), (1.0, 0.0));
    assert!(!runtime.is_transitioning(), "the first motion settled");

    runtime.go_to_scene(&doc, &modules, "corner", &spring, &paused(10.0)).expect("corner");
    let h = 1e-6;
    let start = xy(&mut runtime, &modules, &doc, 10.0);
    let next = xy(&mut runtime, &modules, &doc, 10.0 + h);
    assert_eq!(start, (1.0, 0.0));
    assert!(((next.1 - start.1) / h).abs() < 1e-3, "no velocity to carry: {next:?}");
}

#[test]
fn a_transition_starting_now_shows_its_frozen_values_with_live_states() {
    // The fixture without its `halfway` cue, so moving a driver past 0.5 starts no other transition.
    let mut quiet = document_json();
    quiet["cues"].as_array_mut().expect("cues").retain(|cue| cue["id"] != "halfway");
    let doc = RenderDocument::from_value(&quiet).expect("doc");
    let modules = modules();
    let mut runtime = LiveRuntime::new();
    let before = runtime.evaluate(&doc, &modules, &paused(0.0), &surface());
    assert_eq!(state(&before, "fg", "page"), Some("flat"));
    runtime.go_to_scene(&doc, &modules, "dusk", &linear(), &paused(1.0)).expect("dusk");
    // tide's scroll blend layer, moved the instant the linear transition starts.
    let outcome = runtime.set_driver(&doc, &modules, "scroll", 1.0, &paused(1.0)).expect("scroll");
    assert!(outcome.bound && outcome.crossed.is_empty(), "{outcome:?}");

    let plan = runtime.evaluate(&doc, &modules, &paused(1.0), &surface());
    assert_eq!(plan.transition.as_ref().map(|t| t.progress), Some(0.0));
    assert_eq!(state(&plan, "fg", "page"), Some("steep"), "the layer state is live at progress 0");
    assert_eq!(num(&plan, "fg", "tilt"), 0.0, "nothing has moved yet");
    assert_eq!(lanes(&plan, "fg", "tilt"), &[0.0f32]);

    let halfway = runtime.evaluate(&doc, &modules, &paused(1.5), &surface());
    assert_eq!(halfway.transition.as_ref().map(|t| t.progress), Some(0.5), "still the linear transition");
    assert_eq!(state(&halfway, "fg", "page"), Some("steep"));
    assert_eq!(num(&halfway, "fg", "tilt"), 0.5, "the scene's blend carries the new state");
}

#[test]
fn a_driver_crossing_a_cue_retriggers_its_scene_with_the_default_transition() {
    // The fixture's `halfway` cue names no driver: any driver crossing 0.5 fires it (the schema's
    // "fires when a driver crosses this progress"), and its go_to_scene takes the default request.
    let doc = document();
    let modules = modules();
    let mut runtime = LiveRuntime::new();
    runtime.evaluate(&doc, &modules, &paused(0.0), &surface());
    runtime.go_to_scene(&doc, &modules, "dusk", &linear(), &paused(1.0)).expect("dusk");
    let outcome = runtime.set_driver(&doc, &modules, "scroll", 1.0, &paused(1.0)).expect("scroll");
    assert_eq!(outcome.crossed, ["halfway"]);
    assert_eq!(runtime.active_scene(), Some("dusk"));

    let plan = runtime.evaluate(&doc, &modules, &paused(1.0), &surface());
    assert_eq!(plan.transition.as_ref().map(|t| t.progress), Some(0.0), "restarted now");
    assert_eq!((state(&plan, "fg", "page"), num(&plan, "fg", "tilt")), (Some("steep"), 0.0));

    // The default request is Smooth over 0.55 s, so half a second in it is nearly there, where the
    // linear second it replaced would be halfway.
    let default = SceneTransitionRequest::default();
    assert_eq!((default.duration_secs, default.curve), (0.55, Curve::Spring { bounce: 0.0 }));
    let later = runtime.evaluate(&doc, &modules, &paused(1.5), &surface());
    let progress = later.transition.as_ref().map(|t| t.progress).expect("in flight");
    assert!(progress > 0.9 && progress < 1.1, "{progress}");
    assert_eq!(num(&later, "fg", "tilt"), progress, "tilt runs 0 to 1, so it shows the progress");

    let landed = runtime.evaluate(&doc, &modules, &paused(5.0), &surface());
    assert!(landed.transition.is_none());
    assert_eq!((state(&landed, "fg", "page"), num(&landed, "fg", "tilt")), (Some("steep"), 1.0));
}

// MARK: - Stable time

#[test]
fn a_frame_depends_on_its_clock_not_on_the_frames_before_it() {
    let doc = document();
    let modules = modules();

    // Stepped at 60 fps for 2 s, or jumped straight there: the same plan.
    let mut stepped = LiveRuntime::new();
    let mut last = None;
    for frame in 0..=120 {
        last = Some(stepped.evaluate(&doc, &modules, &FrameClock::running(f64::from(frame) / 60.0), &surface()));
    }
    let mut jumped = LiveRuntime::new();
    let direct = jumped.evaluate(&doc, &modules, &FrameClock::running(2.0), &surface());
    assert_eq!(last.expect("frames"), direct);

    // With a tap on the way, to float precision.
    let mut stepped = LiveRuntime::new();
    let mut jumped = LiveRuntime::new();
    jumped.evaluate(&doc, &modules, &FrameClock::running(0.0), &surface());
    assert!(jumped.trigger_input(&doc, &modules, "fg", "tap", &FrameClock::running(0.5)));
    let mut last = None;
    for frame in 0..=120 {
        let t = f64::from(frame) / 60.0;
        if frame == 30 {
            assert!(stepped.trigger_input(&doc, &modules, "fg", "tap", &FrameClock::running(t)));
        }
        last = Some(stepped.evaluate(&doc, &modules, &FrameClock::running(t), &surface()));
    }
    let last = last.expect("frames");
    let direct = jumped.evaluate(&doc, &modules, &FrameClock::running(2.0), &surface());
    for param in ["lift", "phase", "tilt"] {
        assert!((num(&last, "fg", param) - num(&direct, "fg", param)).abs() < 1e-9, "{param}");
    }
    assert_eq!(state(&last, "fg", "motion"), state(&direct, "fg", "motion"));

    // The same clock twice is the same frame.
    let again = jumped.evaluate(&doc, &modules, &FrameClock::running(2.0), &surface());
    assert_eq!(again, direct);

    // Ten hours in, tide's drift loop is where it was a quarter second in.
    let mut early = LiveRuntime::new();
    let start = early.evaluate(&doc, &modules, &FrameClock::running(0.25), &surface());
    let mut late = LiveRuntime::new();
    late.evaluate(&doc, &modules, &FrameClock::running(0.0), &surface());
    let ten_hours = late.evaluate(&doc, &modules, &FrameClock::running(36_000.25), &surface());
    assert!((num(&ten_hours, "fg", "phase") - num(&start, "fg", "phase")).abs() < 1e-9);
    assert_eq!(state(&ten_hours, "fg", "drift"), state(&start, "fg", "drift"));

    // Transitions keep exact progress far from the clock's origin.
    let mut runtime = LiveRuntime::new();
    let far = 1.0e6;
    runtime.go_to_scene(&doc, &modules, "dusk", &linear(), &paused(far)).expect("dusk");
    let plan = runtime.evaluate(&doc, &modules, &paused(far + 0.5), &surface());
    assert_eq!(plan.transition.as_ref().map(|t| t.progress), Some(0.5));
    assert_eq!(num(&plan, "bg", "tilt"), 58.5);
}
