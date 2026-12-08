//! The built-in `aspect` driver (docs/export-and-player-api.md, section 7, case 5) over the shipped
//! tide (fg) and currents (bg) render modules. A surface's width / height reaches a skin through the
//! ordinary driver path, `LiveRuntime::follow_surface`, and then an actual plan:
//! - a binding with no `input_range` takes the ratio itself, landscape ratios above 1 included, held
//!   only by the param's own `min` and `max`; one with a range maps it like any driver, lag included;
//! - a module's own number input named `aspect` takes it when no binding does;
//! - a rotation through 0.5 fires no `at_progress` cue;
//! - a view with no height (or no area) has no ratio and leaves the driver where it was;
//! - the backing scale and the physical scale change no knob: the ratio is read from points, and
//!   millimetres per point are the same at every backing scale.

use std::fs;

use dotwork_runtime::eval::{
    CueClock, CueClockMode, DriverOutcome, FrameClock, LiveRuntime, ModuleSet, RenderDocument, RenderPlan, Schedule,
    Surface, ASPECT_DRIVER,
};
use serde_json::{json, Value};

const MODULES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../render-host/assets/modules");

fn manifest(id: &str) -> Value {
    let path = format!("{MODULES}/{id}/module.json");
    let text = fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {path}: {e}"));
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("{id}: {e}"))
}

fn modules() -> ModuleSet {
    let mut modules = ModuleSet::new();
    for id in ["tide-wgsl", "currents-wgsl"] {
        assert_eq!(modules.insert_manifest(&manifest(id)).expect(id), id);
    }
    modules
}

/// A skin that frames itself by the view's shape: currents' pool follows the ratio as it is, its
/// lens eases across a range of ratios, and a scroll binding with no range keeps the 0-1 default.
fn framing() -> RenderDocument {
    RenderDocument::from_value(&json!({
        "schema": "render-document/v2",
        "id": "framing",
        "nodes": [
            {"id": "fg", "module": "tide-wgsl", "params": {}},
            {"id": "bg", "module": "currents-wgsl", "preset": "cyan-wake"}
        ],
        "edges": [{"from": {"node": "bg", "port": "out"}, "to": {"node": "fg", "port": "in"}}],
        "output": {"node": "fg", "port": "out"},
        "scenes": [{"id": "dusk", "label": "Dusk", "body": {"kind": "overrides", "params": {"bg": {"tilt": 70}}}}],
        "cues": [
            {"id": "halfway", "at_progress": 0.5, "crossing": "forward", "action": {"action": "go_to_scene", "scene": "dusk"}}
        ],
        "drivers": [
            {"id": "pool-follows-aspect", "driver": "aspect", "kind": "scalar", "target": {"node": "bg", "param": "pool"}},
            {"id": "lens-follows-aspect", "driver": "aspect", "kind": "scalar", "target": {"node": "bg", "param": "fov"},
             "input_range": [0.5, 2.5], "output_range": [20, 60], "curve": "linear",
             "filter": {"filter": "lag", "attack_secs": 0.4, "release_secs": 0.4}},
            {"id": "wobble-follows-scroll", "driver": "scroll", "kind": "scalar", "target": {"node": "fg", "param": "wobble"}}
        ]
    }))
    .expect("document")
}

/// The transition clock at `t`, module states held at 0.
fn at(t: f64) -> FrameClock {
    FrameClock {
        transition_secs: t,
        cue_clock: CueClock { mode: CueClockMode::Paused, secs: 0.0 },
        ambient_secs: t,
        since_last_input_secs: 0.0,
        calm: false,
    }
}

/// A view in points on a 2x screen with 0.1 mm backing pixels.
fn view(width: f64, height: f64) -> Surface {
    Surface { width, height, backing_scale: 2.0, mm_per_px: Some(0.1) }
}

fn num(plan: &RenderPlan, node: &str, param: &str) -> f64 {
    plan.pass(node)
        .unwrap_or_else(|| panic!("no pass {node}"))
        .value(param)
        .and_then(Value::as_f64)
        .unwrap_or_else(|| panic!("{node}.{param} is not a number"))
}

fn state<'a>(plan: &'a RenderPlan, node: &str, layer: &str) -> Option<&'a str> {
    plan.pass(node).and_then(|p| p.layers.get(layer)).and_then(|l| l.state.as_deref())
}

#[test]
fn the_aspect_driver_follows_the_surface_through_bindings() {
    let doc = framing();
    let modules = modules();
    let binding = |id: &str| doc.drivers.iter().find(|b| b.id == id).unwrap_or_else(|| panic!("no binding {id}"));
    let (pool, lens, wobble) =
        (binding("pool-follows-aspect"), binding("lens-follows-aspect"), binding("wobble-follows-scroll"));
    assert!(pool.passthrough, "an aspect binding with no input_range takes the ratio itself");
    assert!(!lens.passthrough && !wobble.passthrough);
    assert_eq!((pool.map(0.4), pool.map(2.4)), (0.4, 2.4), "never squeezed into 0-1");
    assert_eq!(lens.map(1.5), 40.0);
    assert_eq!(lens.map(9.0), 60.0, "a range the binding gives still holds");
    assert_eq!(wobble.map(2.4), 1.0, "other drivers keep the 0-1 default");

    // No surface yet: no ratio, so the params keep their own values.
    let mut rt = LiveRuntime::new();
    assert_eq!(rt.follow_surface(&doc, &modules, &Surface::default(), &at(0.0)), DriverOutcome::default());
    let plan = rt.evaluate(&doc, &modules, &at(0.0), &Surface::default());
    assert_eq!((num(&plan, "bg", "pool"), num(&plan, "bg", "fov")), (1.08, 34.0));
    assert_eq!(rt.driver_value(ASPECT_DRIVER), None);

    // Portrait, 0.4: below pool's own min and below the lens binding's range. A first value lands at
    // once.
    let portrait = view(400.0, 1000.0);
    let outcome = rt.follow_surface(&doc, &modules, &portrait, &at(0.0));
    assert!(outcome.bound && outcome.crossed.is_empty());
    assert_eq!(rt.driver_value(ASPECT_DRIVER), Some(0.4));
    let plan = rt.evaluate(&doc, &modules, &at(0.0), &portrait);
    assert_eq!((num(&plan, "bg", "pool"), num(&plan, "bg", "fov")), (0.8, 20.0));

    // Rotated to landscape, 1.5: through 0.5 without firing `halfway`, which is about progress.
    let landscape = view(1500.0, 1000.0);
    let outcome = rt.follow_surface(&doc, &modules, &landscape, &at(1.0));
    assert!(outcome.bound);
    assert!(outcome.crossed.is_empty(), "aspect fires no at_progress cues");
    let plan = rt.evaluate(&doc, &modules, &at(1.4), &landscape);
    assert_eq!(plan.active_scene, None);
    assert_eq!(num(&plan, "bg", "pool"), 1.5, "the ratio itself, above 1");
    assert_eq!(num(&plan, "bg", "fov"), 32.5, "40 - 20/e one lag later, on the dial's 0.5 step: the lens eases");
    assert_eq!(plan.schedule, Schedule::Animate("driver_filter".to_owned()));
    let plan = rt.evaluate(&doc, &modules, &at(10.0), &landscape);
    assert_eq!(num(&plan, "bg", "fov"), 40.0);
    assert_eq!(plan.schedule, Schedule::Idle);

    // A view with no height has no ratio: the driver stays, and nothing reads an infinite one.
    let flat = view(1500.0, 0.0);
    assert_eq!(flat.aspect(), None);
    let no_ratio =
        [view(0.0, 1000.0), view(f64::INFINITY, 1000.0), view(f64::NAN, 1000.0), view(1500.0, -1.0), view(1e300, 1e-300)];
    for surface in no_ratio {
        assert_eq!(surface.aspect(), None, "{surface:?}");
    }
    assert_eq!(rt.follow_surface(&doc, &modules, &flat, &at(10.0)), DriverOutcome::default());
    assert_eq!(rt.driver_value(ASPECT_DRIVER), Some(1.5));
    let plan = rt.evaluate(&doc, &modules, &at(10.0), &flat);
    assert_eq!(num(&plan, "bg", "pool"), 1.5);
    for pass in &plan.passes {
        assert!(pass.packed.floats.iter().all(|f| f.is_finite()), "{} packs a value that isn't finite", pass.node_id);
    }

    // Wider still: the ratio passes through, up to pool's own max.
    for (width, expected) in [(2400.0, 2.4), (3000.0, 2.5)] {
        let wide = view(width, 1000.0);
        rt.follow_surface(&doc, &modules, &wide, &at(11.0));
        assert_eq!(num(&rt.evaluate(&doc, &modules, &at(11.0), &wide), "bg", "pool"), expected, "{width} x 1000");
    }
    assert_eq!(rt.driver_value(ASPECT_DRIVER), Some(3.0));
}

#[test]
fn backing_and_physical_scale_move_no_knob() {
    let doc = framing();
    let modules = modules();
    let mut frames = Vec::new();
    for scale in [1.0, 2.0, 3.0] {
        let surface = Surface { width: 1500.0, height: 1000.0, backing_scale: scale, mm_per_px: Some(0.2 / scale) };
        assert_eq!(surface.aspect(), Some(1.5), "read from points, whatever the backing scale");
        let mm = surface.mm_per_point().expect("a physical scale");
        assert!((mm - 0.2).abs() < 1e-12, "{mm} mm per point at {scale} pixels per point");

        let mut rt = LiveRuntime::new();
        assert!(rt.follow_surface(&doc, &modules, &surface, &at(0.0)).bound);
        let plan = rt.evaluate(&doc, &modules, &at(0.0), &surface);
        assert_eq!((plan.frame_uniforms.backing_scale, plan.frame_uniforms.mm_per_px), (scale, Some(0.2 / scale)));
        assert_eq!(num(&plan, "bg", "pool"), 1.5);

        // A new backing or physical scale, or a resize that keeps the ratio, sets nothing.
        for same_ratio in [
            Surface { backing_scale: 1.0, mm_per_px: None, ..surface },
            Surface { width: 3000.0, height: 2000.0, ..surface },
        ] {
            assert_eq!(rt.follow_surface(&doc, &modules, &same_ratio, &at(1.0)), DriverOutcome::default());
        }
        assert_eq!(rt.driver_value(ASPECT_DRIVER), Some(1.5));
        frames.push(plan.passes);
    }
    assert!(frames.windows(2).all(|w| w[0] == w[1]), "the same values and uniforms at every backing scale");
}

#[test]
fn a_module_input_named_aspect_takes_the_ratio() {
    // tide with its scroll input renamed `aspect`, its page layer blending flat at 0.5 to steep at 2.
    let mut tide = manifest("tide-wgsl");
    tide["inputs"][1]["id"] = json!("aspect");
    tide["layers"][2]["blend"] =
        json!({"input": "aspect", "stops": [{"at": 0.5, "state": "flat"}, {"at": 2.0, "state": "steep"}]});
    let mut modules = ModuleSet::new();
    modules.insert_manifest(&tide).expect("tide");
    let doc = RenderDocument::from_value(&json!({
        "schema": "render-document/v2",
        "id": "page",
        "nodes": [{"id": "fg", "module": "tide-wgsl", "params": {}}],
        "output": {"node": "fg", "port": "out"}
    }))
    .expect("document");

    let mut rt = LiveRuntime::new();
    for (step, (width, tilt, page)) in
        [(1250.0, 0.5, "steep"), (1850.0, 0.9, "steep"), (2600.0, 1.0, "steep"), (400.0, 0.0, "flat")].into_iter().enumerate()
    {
        let surface = view(width, 1000.0);
        let clock = at(step as f64);
        assert!(rt.follow_surface(&doc, &modules, &surface, &clock).bound, "tide's own aspect input takes it");
        let plan = rt.evaluate(&doc, &modules, &clock, &surface);
        assert_eq!((num(&plan, "fg", "tilt"), state(&plan, "fg", "page")), (tilt, Some(page)), "{width} x 1000");
    }
}
