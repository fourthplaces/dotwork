//! RenderPlan evaluation over the shipped tide and currents render modules: value layering, states
//! on the cue clock, scene transitions (frozen `from_passes`, live `to_passes`, blending, landing),
//! a spring that keeps its velocity when interrupted, cameras along the shorter arc, cues, drivers
//! through their lag filters and crossings, seeded rolls with the dice ledger, slots and overlays,
//! the schedule, and the wire shape.

use std::collections::HashSet;
use std::fs;

use dotwork_runtime::eval::plan::{
    CueAction, CueClock, CueClockMode, Crossing, PlanError, SceneTransitionRequest,
};
use dotwork_runtime::eval::{
    evaluate_render_plan, Curve, FrameClock, LiveRuntime, ModuleSet, RenderDocument, RenderPlan, RollMode, Schedule,
    Surface,
};
use serde_json::{json, Map, Value};

const MODULES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../render-host/assets/modules");

fn manifest(id: &str) -> Value {
    let path = format!("{MODULES}/{id}/module.json");
    let text = fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {path}: {e}"));
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("{path}: {e}"))
}

fn modules() -> ModuleSet {
    let mut modules = ModuleSet::new();
    for id in ["tide-wgsl", "currents-wgsl"] {
        assert_eq!(modules.insert_manifest(&manifest(id)).expect(id), id);
    }
    modules
}

/// A tide (fg) drawn over currents (bg), with scenes, cues and a driver as
/// libs/render-host/src/modules.ts writes them.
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
        "scenes": [
            {"id": "dawn", "label": "Dawn", "body": {"kind": "overrides",
                "params": {"fg": {"top": "#ffd1dc", "bands": 6}, "bg": {"tilt": 30}},
                "states": {"bg": {"water": "calm"}}}},
            {"id": "dusk", "label": "Dusk", "body": {"kind": "overrides", "params": {"bg": {"tilt": 70}}}},
            {"id": "low", "body": {"kind": "overrides", "params": {"bg": {"tilt": 30}}}},
            {"id": "high", "body": {"kind": "overrides", "params": {"bg": {"tilt": 70}}}}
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

/// The cue clock paused at 0 (states hold still), the transition clock at `t`.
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
    Surface { width: 800.0, height: 600.0, backing_scale: 2.0, mm_per_px: Some(0.25) }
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

fn lanes<'a>(plan: &'a RenderPlan, node: &str, param: &str) -> &'a [f32] {
    let pass = plan.pass(node).unwrap_or_else(|| panic!("no pass {node}"));
    let field = pass.packed.layout.iter().find(|f| f.param == param).unwrap_or_else(|| panic!("no lane {param}"));
    &pass.packed.floats[field.offset..field.offset + field.width]
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-9
}

#[test]
fn documents_read_bare_and_studio_forms() {
    let doc = document();
    assert_eq!(doc.revision, 7);
    assert_eq!(doc.nodes.len(), 2);
    assert_eq!(doc.node_order(), vec![1, 0], "bg feeds fg, so bg draws first");
    let dawn = doc.scene("dawn").expect("dawn");
    assert_eq!(dawn.params["fg"]["bands"], json!(6));
    assert_eq!(dawn.states["bg"], vec![("water".to_owned(), "calm".to_owned())]);
    assert_eq!(
        doc.cue("lift").map(|c| &c.action),
        Some(&CueAction::TriggerInput { node: "fg".to_owned(), input: "tap".to_owned() })
    );
    let halfway = doc.cue("halfway").expect("halfway");
    assert_eq!((halfway.at_progress, halfway.crossing), (Some(0.5), Crossing::Forward));
    assert_eq!(halfway.action, CueAction::GoToScene { scene: "dusk".to_owned() });
    let binding = &doc.drivers[0];
    assert_eq!((binding.driver.as_str(), binding.node.as_str(), binding.param.as_str()), ("progress", "fg", "wobble"));
    assert!(close(binding.map(0.5), 0.5));
    assert!(close(binding.map(7.0), 0.8) && close(binding.map(-1.0), 0.2), "driver input is held to its range");
    assert_eq!(binding.lag.map(|l| (l.attack_secs, l.release_secs)), Some((0.5, 0.25)));

    let studio = RenderDocument::from_value(&json!({
        "revision": 9,
        "published": document_json(),
        "locked_params": [{"node": "fg", "param": "top"}]
    }))
    .expect("studio document");
    assert_eq!(studio.revision, 9);
    assert_eq!(studio.locked, vec![("fg".to_owned(), "top".to_owned())]);
    assert_eq!(studio.nodes, doc.nodes);

    assert!(RenderDocument::from_value(&json!({"nodes": [{"id": "x"}]})).is_err(), "a node needs a module");
    let cyclic = RenderDocument::from_value(&json!({
        "nodes": [{"id": "a", "module": "m"}, {"id": "b", "module": "m"}, {"id": "c", "module": "m"}],
        "edges": [{"from": "a", "to": "b"}, {"from": "b", "to": "a"}, {"from": {"node": "c"}, "to": {"node": "a"}}]
    }))
    .expect("cyclic");
    assert_eq!(cyclic.node_order(), vec![2, 0, 1], "a cycle keeps document order");
}

#[test]
fn passes_layer_defaults_presets_params_and_states() {
    let doc = document();
    let modules = modules();
    let mut runtime = LiveRuntime::new();
    let plan = evaluate_render_plan(&doc, &modules, &mut runtime, &FrameClock::running(3.0), &surface());

    assert_eq!(plan.document_revision, 7);
    assert_eq!(plan.passes.iter().map(|p| p.node_id.as_str()).collect::<Vec<_>>(), vec!["bg", "fg"]);
    assert_eq!(plan.active_scene, None);
    assert!(plan.transition.is_none());

    // fg: tide's defaults, the node's own bands, and its drift loop 3 s into 12 s.
    assert_eq!(num(&plan, "fg", "bands"), 12.0);
    assert_eq!(value(&plan, "fg", "top"), &json!("#f7c873"));
    assert_eq!(value(&plan, "fg", "shape"), &json!("bands"));
    assert!(close(num(&plan, "fg", "phase"), 0.25));
    assert_eq!(num(&plan, "fg", "lift"), 0.0);
    let fg = plan.pass("fg").expect("fg");
    assert_eq!(fg.module_id, "tide-wgsl");
    assert_eq!(fg.layers["drift"].state.as_deref(), Some("end"));
    assert!(close(fg.layers["drift"].progress, 0.25));
    assert_eq!(fg.layers["motion"].state.as_deref(), Some("calm"));
    assert_eq!(fg.layers["page"].state.as_deref(), Some("flat"));
    assert!(!fg.needs_prepare);
    assert_eq!(lanes(&plan, "fg", "bands"), &[12.0f32]);
    assert_eq!(fg.packed.floats.len(), 20);

    // bg: currents with the cyan-wake preset, its water layer at rest stirred.
    assert_eq!(value(&plan, "bg", "ink"), &json!("#a3d5ea"));
    assert_eq!(num(&plan, "bg", "lines"), 132.0);
    assert!(close(num(&plan, "bg", "wake"), 0.21));
    assert_eq!(num(&plan, "bg", "tilt"), 47.0);
    assert_eq!(num(&plan, "bg", "stir"), 1.0);

    assert_eq!(plan.schedule, Schedule::Animate("state_transition".to_owned()), "tide's drift loop runs");
    assert_eq!(plan.frame_uniforms.width, 800.0);
    assert_eq!(plan.frame_uniforms.cue_secs, 3.0);
    assert_eq!(plan.frame_uniforms.mm_per_px, Some(0.25));

    // With the cue clock paused nothing moves, so the host may stop drawing.
    let still = runtime.evaluate(&doc, &modules, &paused(3.0), &surface());
    assert_eq!(still.schedule, Schedule::Idle);

    let wire = plan.to_value();
    assert_eq!(wire["document_revision"], json!(7));
    assert_eq!(wire["passes"][1]["node_id"], json!("fg"));
    assert_eq!(wire["passes"][1]["values"]["bands"], json!({"kind": "float", "value": 12}));
    assert_eq!(wire["passes"][1]["values"]["shape"], json!({"kind": "choice", "value": "bands"}));
    assert_eq!(wire["passes"][1]["values"]["grain"], json!({"kind": "bool", "value": true}));
    assert_eq!(wire["passes"][1]["packed"]["floats"].as_array().map(Vec::len), Some(20));
    assert_eq!(wire["passes"][1]["layers"]["motion"], json!({"state": "calm", "progress": 1}));
    assert_eq!(wire["schedule"], json!({"schedule": "animate", "reason": "state_transition"}));
    assert_eq!(wire["transition"], Value::Null);
    assert_eq!(wire["active_scene"], Value::Null);
    assert_eq!(wire["frame_uniforms"]["backing_scale"], json!(2));
}

#[test]
fn a_scene_blends_from_frozen_values_and_lands() {
    let doc = document();
    let modules = modules();
    let mut runtime = LiveRuntime::new();
    runtime.evaluate(&doc, &modules, &paused(0.0), &surface());
    let linear = SceneTransitionRequest { duration_secs: 1.0, curve: Curve::Linear, mode: "auto".to_owned() };
    runtime.go_to_scene(&doc, &modules, "dawn", &linear, &paused(1.0)).expect("dawn");
    assert_eq!(runtime.active_scene(), Some("dawn"));
    assert!(runtime.is_transitioning());

    let plan = runtime.evaluate(&doc, &modules, &paused(1.5), &surface());
    let transition = plan.transition.as_ref().expect("mid-transition");
    assert_eq!((transition.from_scene.as_str(), transition.to_scene.as_str()), ("", "dawn"));
    assert_eq!(transition.progress, 0.5);
    assert_eq!(transition.settle_tail_secs, None);
    assert_eq!(plan.schedule, Schedule::Animate("scene_transition".to_owned()));

    // The live scene values are the target; what shows is halfway there.
    let from = transition.from_passes.iter().find(|p| p.node_id == "fg").expect("from fg");
    let to = transition.to_passes.iter().find(|p| p.node_id == "fg").expect("to fg");
    assert_eq!(from.value("bands"), Some(&json!(12)));
    assert_eq!(to.value("bands"), Some(&json!(6)));
    assert_eq!(num(&plan, "fg", "bands"), 9.0);
    assert_eq!(lanes(&plan, "fg", "bands"), &[9.0f32]);
    let top = lanes(&plan, "fg", "top");
    let field = to.packed.layout.iter().find(|f| f.param == "top").expect("top");
    for (i, got) in top.iter().enumerate() {
        let (a, b) = (f64::from(from.packed.floats[field.offset + i]), f64::from(to.packed.floats[field.offset + i]));
        assert_eq!(*got, (a + (b - a) * 0.5) as f32, "top lane {i}");
    }
    assert_eq!(num(&plan, "bg", "tilt"), 38.5);
    // The scene pins bg's water calm at once; the scene's blend carries the change.
    assert_eq!(num(&plan, "bg", "stir"), 0.5);

    let wire = plan.to_value();
    assert_eq!(wire["transition"]["to_scene"], json!("dawn"));
    assert_eq!(wire["transition"]["progress"], json!(0.5));
    assert_eq!(wire["transition"]["from_passes"].as_array().map(Vec::len), Some(2));
    assert_eq!(wire["active_scene"], json!("dawn"));

    let landed = runtime.evaluate(&doc, &modules, &paused(2.0), &surface());
    assert!(landed.transition.is_none());
    assert!(!runtime.is_transitioning());
    assert_eq!(num(&landed, "fg", "bands"), 6.0);
    assert_eq!(value(&landed, "fg", "top"), &json!("#ffd1dc"));
    assert_eq!(num(&landed, "bg", "tilt"), 30.0);
    assert_eq!(num(&landed, "bg", "stir"), 0.0);
    assert_eq!(landed.pass("bg").expect("bg").layers["water"].state.as_deref(), Some("calm"));
    assert_eq!(landed.schedule, Schedule::Idle);
}

#[test]
fn calm_cuts_and_unknown_scenes() {
    let doc = document();
    let modules = modules();
    let mut runtime = LiveRuntime::new();
    let mut calm = paused(0.0);
    calm.calm = true;
    runtime.go_to_scene(&doc, &modules, "dusk", &SceneTransitionRequest::default(), &calm).expect("dusk");
    assert!(!runtime.is_transitioning(), "reduced motion lands at once");
    assert_eq!(num(&runtime.evaluate(&doc, &modules, &calm, &surface()), "bg", "tilt"), 70.0);

    let cut = SceneTransitionRequest { mode: "cut".to_owned(), ..SceneTransitionRequest::default() };
    runtime.go_to_scene(&doc, &modules, "low", &cut, &paused(1.0)).expect("low");
    assert!(!runtime.is_transitioning(), "a cut lands at once");
    assert_eq!(num(&runtime.evaluate(&doc, &modules, &paused(1.0), &surface()), "bg", "tilt"), 30.0);

    let none = SceneTransitionRequest { duration_secs: 0.0, ..SceneTransitionRequest::default() };
    runtime.go_to_scene(&doc, &modules, "high", &none, &paused(2.0)).expect("high");
    assert!(!runtime.is_transitioning());

    let err: PlanError = runtime.go_to_scene(&doc, &modules, "nowhere", &none, &paused(3.0)).expect_err("no scene");
    assert_eq!(err.to_string(), "No scene nowhere.");
    assert_eq!(runtime.active_scene(), Some("high"), "a refused scene changes nothing");

    let request = SceneTransitionRequest::from_value(&json!({"duration_secs": 0.35, "curve": "snappy", "mode": "cross_dissolve"}));
    assert_eq!(request.duration_secs, 0.35);
    assert_eq!(request.curve, Curve::Spring { bounce: 0.15 });
    assert_eq!(request.mode, "cross_dissolve");
    assert_eq!(SceneTransitionRequest::from_value(&Value::Null), SceneTransitionRequest::default());
}

#[test]
fn an_interrupted_spring_keeps_its_velocity() {
    // Only bg's tilt differs between the scenes, so the new motion's direction is the old one's
    // line and the projected velocity is exact.
    let doc = document();
    let modules = modules();
    let mut runtime = LiveRuntime::new();
    let smooth = SceneTransitionRequest::default();
    assert_eq!(smooth.curve, Curve::Spring { bounce: 0.0 });
    let smooth = SceneTransitionRequest { duration_secs: 1.0, ..smooth };
    runtime.go_to_scene(&doc, &modules, "low", &smooth, &paused(0.0)).expect("low");

    let h = 1e-6;
    let tilt = |runtime: &mut LiveRuntime, t: f64| {
        num(&runtime.evaluate(&doc, &modules, &paused(t), &surface()), "bg", "tilt")
    };
    let before = tilt(&mut runtime, 0.3 - h);
    let at = tilt(&mut runtime, 0.3);
    let v_before = (at - before) / h;
    assert!(v_before < -10.0, "heading down to 30 fast: {v_before}");

    runtime.go_to_scene(&doc, &modules, "high", &smooth, &paused(0.3)).expect("high");
    assert_eq!(tilt(&mut runtime, 0.3), at, "the new transition starts where the old one was");
    let after = tilt(&mut runtime, 0.3 + h);
    let v_after = (after - at) / h;
    assert!(
        (v_after - v_before).abs() <= 1e-3 * v_before.abs(),
        "velocity carried through the interruption: {v_before} before, {v_after} after"
    );

    let plan = runtime.evaluate(&doc, &modules, &paused(0.5), &surface());
    let transition = plan.transition.as_ref().expect("still moving");
    assert_eq!((transition.from_scene.as_str(), transition.to_scene.as_str()), ("low", "high"));
    assert!(
        transition.settle_tail_secs.is_some_and(|s| s > 0.0),
        "turning a motion around takes the spring past its nominal duration"
    );
    let done = runtime.evaluate(&doc, &modules, &paused(10.0), &surface());
    assert!(done.transition.is_none());
    assert_eq!(num(&done, "bg", "tilt"), 70.0);
}

#[test]
fn cameras_blend_along_the_shorter_arc() {
    let mut modules = ModuleSet::new();
    modules
        .insert_manifest(&json!({
            "schema": "render-module/v2",
            "id": "orbit",
            "params": [
                {"id": "cam", "type": "camera3d",
                 "default": {"yaw_deg": 170, "pitch_deg": 10, "distance": 4, "fov_deg": 40, "target": [0, 0, 0]}},
                {"id": "glow", "type": "number", "min": 0, "max": 1, "default": 0.5}
            ]
        }))
        .expect("orbit");
    let doc = RenderDocument::from_value(&json!({
        "nodes": [{"id": "view", "module": "orbit"}],
        "scenes": [{"id": "west", "body": {"kind": "overrides", "params": {"view": {"cam":
            {"yaw_deg": -170, "pitch_deg": 10, "distance": 4, "fov_deg": 40, "target": [0, 0, 0]}}}}}]
    }))
    .expect("doc");
    let mut runtime = LiveRuntime::new();
    let linear = SceneTransitionRequest { duration_secs: 1.0, curve: Curve::Linear, mode: "auto".to_owned() };
    runtime.go_to_scene(&doc, &modules, "west", &linear, &paused(0.0)).expect("west");

    for (t, yaw) in [(0.25, 175.0), (0.5, 180.0), (0.75, 185.0)] {
        let plan = runtime.evaluate(&doc, &modules, &paused(t), &surface());
        let cam = value(&plan, "view", "cam");
        assert_eq!(cam["yaw_deg"].as_f64(), Some(yaw), "t={t}: through 180, not through 0");
        assert_eq!(cam["pitch_deg"].as_f64(), Some(10.0));
        assert_eq!(cam["target"], json!([0, 0, 0]));
        let packed = lanes(&plan, "view", "cam");
        assert_eq!(packed.len(), 8);
        assert_eq!(packed[0], yaw as f32, "t={t}: the packed yaw takes the same arc");
        assert_eq!(&packed[1..4], &[10.0f32, 4.0, 40.0]);
        assert_eq!(plan.to_value()["passes"][0]["values"]["cam"]["kind"], json!("camera3d"));
    }
    let landed = runtime.evaluate(&doc, &modules, &paused(1.0), &surface());
    assert_eq!(value(&landed, "view", "cam")["yaw_deg"].as_f64(), Some(-170.0));
    assert_eq!(lanes(&landed, "view", "cam")[0], -170.0);
}

#[test]
fn cues_fire_triggers_and_scenes() {
    let doc = document();
    let modules = modules();
    let mut runtime = LiveRuntime::new();
    runtime.evaluate(&doc, &modules, &FrameClock::running(0.0), &surface());

    assert_eq!(runtime.fire_cue(&doc, &modules, "lift", &FrameClock::running(1.0)), Ok(true));
    let plan = runtime.evaluate(&doc, &modules, &FrameClock::running(1.45), &surface());
    let motion = &plan.pass("fg").expect("fg").layers["motion"];
    assert_eq!(motion.state.as_deref(), Some("raised"));
    assert!(motion.progress > 0.0 && motion.progress < 1.0);
    let lift = num(&plan, "fg", "lift");
    assert!(lift > 0.0 && lift < 1.0, "lifting: {lift}");
    assert_eq!(plan.schedule, Schedule::Animate("state_transition".to_owned()));
    let plan = runtime.evaluate(&doc, &modules, &FrameClock::running(2.5), &surface());
    assert_eq!(num(&plan, "fg", "lift"), 1.0);

    // A cue the document doesn't list fires the trigger input of that name on every node.
    assert_eq!(runtime.fire_cue(&doc, &modules, "tap", &FrameClock::running(3.0)), Ok(true));
    let plan = runtime.evaluate(&doc, &modules, &FrameClock::running(3.0), &surface());
    assert_eq!(plan.pass("fg").expect("fg").layers["motion"].state.as_deref(), Some("calm"));
    assert_eq!(plan.pass("bg").expect("bg").layers["water"].state.as_deref(), Some("calm"));
    assert!(runtime.fire_cue(&doc, &modules, "nope", &FrameClock::running(3.0)).is_err());

    assert_eq!(runtime.fire_cue(&doc, &modules, "halfway", &FrameClock::running(4.0)), Ok(true));
    assert_eq!(runtime.active_scene(), Some("dusk"));
    assert!(runtime.is_transitioning());
}

#[test]
fn drivers_follow_their_lag_filters() {
    let mut doc = document();
    doc.cues.clear();
    let modules = modules();
    let mut runtime = LiveRuntime::new();
    runtime.evaluate(&doc, &modules, &paused(0.0), &surface());

    let outcome = runtime.set_driver(&doc, &modules, "progress", 0.25, &paused(0.0)).expect("driver");
    assert!(outcome.bound && outcome.crossed.is_empty());
    assert_eq!(runtime.driver_value("progress"), Some(0.25));
    let plan = runtime.evaluate(&doc, &modules, &paused(0.0), &surface());
    assert!(close(num(&plan, "fg", "wobble"), 0.35), "the first value lands at once");
    assert_eq!(plan.schedule, Schedule::Idle);

    // Rising: the attack time constant, 0.5 s.
    runtime.set_driver(&doc, &modules, "progress", 1.0, &paused(1.0)).expect("driver");
    let plan = runtime.evaluate(&doc, &modules, &paused(1.5), &surface());
    let lagged: f64 = 0.8 + (0.35 - 0.8) * (-1.0f64).exp();
    assert!(close(num(&plan, "fg", "wobble"), (lagged * 100.0).round() / 100.0), "one time constant in");
    assert_eq!(plan.schedule, Schedule::Animate("driver_filter".to_owned()));
    let plan = runtime.evaluate(&doc, &modules, &paused(20.0), &surface());
    assert!(close(num(&plan, "fg", "wobble"), 0.8));
    assert_eq!(plan.schedule, Schedule::Idle, "a settled filter asks for no frames");

    // Falling: the release time constant, 0.25 s.
    runtime.set_driver(&doc, &modules, "progress", 0.0, &paused(20.0)).expect("driver");
    let plan = runtime.evaluate(&doc, &modules, &paused(20.25), &surface());
    let lagged: f64 = 0.2 + (0.8 - 0.2) * (-1.0f64).exp();
    assert!(close(num(&plan, "fg", "wobble"), (lagged * 100.0).round() / 100.0));

    // A driver with no binding feeds the module's own input of that name: tide's scroll blend.
    let outcome = runtime.set_driver(&doc, &modules, "scroll", 0.75, &paused(21.0)).expect("scroll");
    assert!(outcome.bound);
    let plan = runtime.evaluate(&doc, &modules, &paused(21.0), &surface());
    assert!(close(num(&plan, "fg", "tilt"), 0.75));
    assert_eq!(plan.pass("fg").expect("fg").layers["page"].state.as_deref(), Some("steep"));

    let unbound = runtime.set_driver(&doc, &modules, "nothing", 0.5, &paused(21.0)).expect("unbound");
    assert!(!unbound.bound);
    assert!(runtime.set_driver(&doc, &modules, "progress", f64::NAN, &paused(21.0)).is_err());
}

#[test]
fn driver_crossings_fire_cues() {
    let doc = document();
    let modules = modules();
    let mut runtime = LiveRuntime::new();
    runtime.evaluate(&doc, &modules, &paused(0.0), &surface());
    let crossed = |o: dotwork_runtime::eval::plan::DriverOutcome| o.crossed;
    assert!(crossed(runtime.set_driver(&doc, &modules, "progress", 0.25, &paused(0.0)).expect("set")).is_empty());
    assert!(runtime.active_scene().is_none());
    assert_eq!(
        crossed(runtime.set_driver(&doc, &modules, "progress", 0.75, &paused(1.0)).expect("set")),
        vec!["halfway".to_owned()]
    );
    assert_eq!(runtime.active_scene(), Some("dusk"));
    // `forward` only: going back over 0.5 fires nothing.
    assert!(crossed(runtime.set_driver(&doc, &modules, "progress", 0.25, &paused(2.0)).expect("set")).is_empty());
}

#[test]
fn rolls_are_seeded_and_leave_locked_hidden_and_fixed_params() {
    let mut doc = document();
    doc.locked.push(("fg".to_owned(), "top".to_owned()));
    let modules = modules();
    let roll = |seed: &str| {
        let mut runtime = LiveRuntime::new();
        runtime.evaluate(&doc, &modules, &paused(0.0), &surface());
        let rolls = runtime.roll(&doc, &modules, seed, RollMode::SweetOnly, &paused(0.0));
        let plan = runtime.evaluate(&doc, &modules, &paused(0.0), &surface());
        (rolls, plan)
    };
    let (rolls, plan) = roll("seed-1");
    let (again, _) = roll("seed-1");
    assert_eq!(rolls, again, "the same seed rolls the same values");
    let (other, _) = roll("seed-2");
    assert_ne!(rolls, other);

    let fg = rolls.iter().find(|r| r.node == "fg").expect("fg roll");
    assert_eq!(fg.result.skipped.get("top").map(String::as_str), Some("locked"));
    let rolled: HashSet<&str> = fg.result.rolled.iter().map(|r| r.id.as_str()).collect();
    let visible: HashSet<&str> = ["bottom", "shape", "bands", "wobble", "grain", "seed"].into_iter().collect();
    assert_eq!(rolled, visible, "every visible, unlocked param; hidden ones only when named");
    let bands = fg.result.values["bands"].as_f64().expect("bands");
    assert!((6.0..=14.0).contains(&bands) && bands.fract() == 0.0, "bands in its sweet range, on its step: {bands}");
    let wobble = fg.result.values["wobble"].as_f64().expect("wobble");
    assert!((0.15..=0.6).contains(&wobble));
    let bottom = fg.result.values["bottom"].as_str().expect("bottom");
    assert!(["#1f3a8a", "#0b3d2e", "#5b1d5e", "#1b1a1f"].contains(&bottom), "bottom from its palette: {bottom}");

    let bg = rolls.iter().find(|r| r.node == "bg").expect("bg roll");
    assert!(bg.result.rolled.iter().all(|r| r.id != "stir"), "hidden params don't roll");

    // The dice ledger records the roll; the values themselves are the caller's to apply.
    let ledger = &plan.dice_ledger["fg"];
    assert_eq!(ledger.len(), fg.result.rolled.len());
    assert_eq!(ledger["bands"].value.value, fg.result.values["bands"]);
    assert!(ledger.values().all(|e| !e.explored_outside_sweet));
    assert_eq!(num(&plan, "fg", "bands"), 12.0);
    assert_eq!(plan.to_value()["dice_ledger"]["fg"]["shape"]["value"]["kind"], json!("choice"));
}

#[test]
fn slots_overlays_and_reset() {
    let mut modules = ModuleSet::new();
    modules
        .insert_manifest(&json!({
            "schema": "render-module/v2",
            "id": "print",
            "inputs": [
                {"id": "photo", "kind": "image", "port": "surface", "required": true},
                {"id": "tap", "kind": "trigger", "port": "signal", "required": true}
            ],
            "params": [{"id": "ink", "type": "color", "default": "#000000"}]
        }))
        .expect("print");
    let doc = RenderDocument::from_value(&json!({
        "nodes": [{"id": "p", "module": "print"}],
        "scenes": [{"id": "green", "body": {"kind": "overrides", "params": {"p": {"ink": "#00ff00"}}}}]
    }))
    .expect("doc");
    let mut runtime = LiveRuntime::new();
    let plan = runtime.evaluate(&doc, &modules, &paused(0.0), &surface());
    assert!(plan.pass("p").expect("p").needs_prepare, "a required surface input has no source yet");

    let photo = json!({"kind": "asset", "asset_id": "asset-1"});
    runtime.set_slot("p", "photo", photo.clone());
    let plan = runtime.evaluate(&doc, &modules, &paused(0.0), &surface());
    let pass = plan.pass("p").expect("p");
    assert!(!pass.needs_prepare);
    assert_eq!(pass.resolved_slots.get("photo"), Some(&photo));
    runtime.set_slot("p", "photo", json!({"kind": "clear"}));
    assert!(runtime.evaluate(&doc, &modules, &paused(0.0), &surface()).pass("p").expect("p").needs_prepare);

    let cut = SceneTransitionRequest { mode: "cut".to_owned(), ..SceneTransitionRequest::default() };
    runtime.go_to_scene(&doc, &modules, "green", &cut, &paused(0.0)).expect("green");
    assert_eq!(value(&runtime.evaluate(&doc, &modules, &paused(0.0), &surface()), "p", "ink"), &json!("#00ff00"));
    let mut overlay = Map::new();
    overlay.insert("ink".to_owned(), json!("#FF0000"));
    runtime.set_overlay("p", overlay);
    let plan = runtime.evaluate(&doc, &modules, &paused(0.0), &surface());
    assert_eq!(value(&plan, "p", "ink"), &json!("#ff0000"), "an overlay shows over the scene, clamped");
    runtime.set_overlay("p", Map::new());
    assert_eq!(value(&runtime.evaluate(&doc, &modules, &paused(0.0), &surface()), "p", "ink"), &json!("#00ff00"));

    runtime.reset();
    assert_eq!(runtime.active_scene(), Some("green"), "a reset keeps the scene");
    assert!(runtime.state_run("p").is_none());
    runtime.evaluate(&doc, &modules, &paused(0.0), &surface());
    assert!(runtime.state_run("p").is_some());
}

#[test]
fn frame_clocks_read_from_json() {
    let clock = FrameClock::from_value(&json!({
        "transition_secs": 1.5,
        "cue_clock": {"mode": "free_running", "secs": 2},
        "ambient_secs": 9,
        "since_last_input_secs": 0.25,
        "calm": true
    }));
    assert_eq!(clock.transition_secs, 1.5);
    assert_eq!(clock.cue_clock, CueClock { mode: CueClockMode::FreeRunning, secs: 2.0 });
    assert_eq!((clock.ambient_secs, clock.since_last_input_secs, clock.calm), (9.0, 0.25, true));
    let empty = FrameClock::from_value(&json!({}));
    assert_eq!(empty, FrameClock::default());
    assert_eq!(empty.cue_clock.mode, CueClockMode::Paused);
}
