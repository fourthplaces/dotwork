//! The lean player over a `.dotwork` built from the shipped tide (fg) and currents (bg) render
//! modules and tide's compiled shaders: loading and the saved config, the public interface (sweet
//! guard, roles, slots, scenes, states, cues, drivers, rolls), events, the clock and lifecycle, frame
//! rates, the surface and the built-in aspect driver it sets, packed uniform reads, frames at
//! controlled times (any seek order, through interrupted springs and cues, against a host drawing
//! live), a bounded control history, media and preload metadata, refusals, the render-bundle/v2
//! form, and the crate's dependency boundary (dotwork-schema, dotwork-eval and the pure
//! dotwork-core under it, over serde).

use std::fs;

use dotwork_player_ffi::{
    AssetUse, Curve, CueSource, ErrorKind, FrameAt, FrameRate, Player, PlayerEvent, PlayerOptions, Preload, RenderPlan,
    RollMode, SceneTransitionRequest, SlotInputValue, TimedEvent, ASPECT_DRIVER, MAX_STEP_SECS,
};
use serde_json::{json, Value};

const ASSETS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../render-host/assets");

fn read(path: &str) -> String {
    fs::read_to_string(path).unwrap_or_else(|e| panic!("read {path}: {e}"))
}

fn manifest(id: &str) -> Value {
    serde_json::from_str(&read(&format!("{ASSETS}/modules/{id}/module.json"))).expect(id)
}

fn compiled(file: &str) -> String {
    read(&format!("{ASSETS}/compiled/tide-wgsl/{file}"))
}

fn document() -> Value {
    json!({
        "schema": "render-document/v2",
        "id": "harbor",
        "nodes": [
            {"id": "fg", "module": "tide-wgsl", "params": {}},
            {"id": "bg", "module": "currents-wgsl", "preset": "cyan-wake"}
        ],
        "edges": [{"from": {"node": "bg", "port": "out"}, "to": {"node": "fg", "port": "in"}}],
        "output": {"node": "fg", "port": "out"},
        "interface": {
            "params": [
                {"id": "bands", "label": "Bands", "target": {"node": "fg", "param": "bands"}},
                {"id": "wake", "target": {"node": "bg", "param": "wake"}},
                {"id": "shape", "target": {"node": "fg", "param": "shape"}}
            ],
            "roles": [
                {"role": "accent", "targets": [{"node": "fg", "param": "top"}]},
                {"role": "ink", "targets": [{"node": "bg", "param": "ink"}]}
            ],
            "slots": [{"id": "headline", "label": "Headline", "kind": "text", "target": {"node": "fg", "port": "headline"}}],
            "cues": [{"id": "lift", "label": "Lift"}],
            "drivers": [{"id": "progress", "label": "Progress", "kind": "scalar"}]
        },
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

fn bundle() -> Value {
    json!({
        "format": "dotwork.bundle",
        "version": 1,
        "runtimeClass": "sandboxed-gpu",
        "skinHash": "skin-under-test",
        "skin": {
            "document": document(),
            "modules": {"tide-wgsl": manifest("tide-wgsl"), "currents-wgsl": manifest("currents-wgsl")},
            "slots": [{"id": "headline", "kind": "text", "target": {"node": "fg", "port": "headline"},
                       "fallback": "Harbor at dusk", "maxChars": 40}],
            "stages": []
        },
        "config": {
            "params": {"fg": {"bands": 10}},
            "roles": {"ink": "#B9EAA3"},
            "states": {"bg": {"water": "calm"}},
            "transition": {"curve": "linear", "duration": 1.0},
            "locks": [{"node": "fg", "param": "top"}],
            "seed": "story-104"
        },
        "baked": {
            "shaders": {"tide-wgsl": {
                "targets": {"metal_msl": compiled("shader.metal"), "glsl_es300": compiled("shader.glsl"), "wgsl": compiled("shader.wgsl")},
                "entry_points": ["vs_main", "fs_main"]
            }},
            "assets": {"poster": {"mimeType": "image/webp", "hash": "poster-content-hash", "chunk": "poster.webp"}},
            "poster": "poster"
        }
    })
}

fn player() -> Player {
    Player::from_json(&bundle().to_string(), PlayerOptions::default()).expect("player")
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

fn kind<T: std::fmt::Debug>(result: Result<T, dotwork_player_ffi::PlayerError>) -> ErrorKind {
    result.expect_err("refused").kind
}

#[test]
fn a_dotwork_loads_with_its_saved_config() {
    let mut p = player();
    assert_eq!(p.runtime_class(), "sandboxed-gpu");
    assert_eq!(p.skin_hash(), Some("skin-under-test"));
    assert_eq!(p.seed(), "story-104");

    let iface = p.interface();
    assert_eq!(iface.params.iter().map(|c| c.id.as_str()).collect::<Vec<_>>(), ["bands", "wake", "shape"]);
    assert_eq!(iface.param("bands").and_then(|c| c.sweet_range()), Some((6.0, 14.0)));
    assert_eq!(iface.param("wake").and_then(|c| c.sweet_range()), Some((0.1, 0.22)));
    assert_eq!(iface.param("shape").and_then(|c| c.sweet_range()), None, "choices have no sweet range");
    assert_eq!(iface.role("ink").map(|r| r.targets.clone()), Some(vec![("bg".to_owned(), "ink".to_owned())]));
    assert_eq!(iface.slot("headline").and_then(|s| s.fallback.as_deref()), Some("Harbor at dusk"));
    assert_eq!(iface.scenes.iter().map(|s| s.id.as_str()).collect::<Vec<_>>(), ["dawn", "dusk"]);
    let wire = iface.to_value();
    assert_eq!(wire["params"][0]["kind"], json!("number"));
    assert_eq!(wire["params"][0]["sweet"], json!([6, 14]));
    assert_eq!(wire["drivers"][0], json!({"id": "progress", "label": "Progress", "kind": "scalar"}));

    // The bundle's compiled shaders and poster, as carried.
    let shader = p.shader("tide-wgsl").expect("tide shaders");
    assert_eq!(shader.targets.metal_msl.as_deref(), Some(compiled("shader.metal").as_str()));
    assert_eq!(shader.targets.glsl_es300.as_deref(), Some(compiled("shader.glsl").as_str()));
    assert!(p.shader("currents-wgsl").is_none());
    let (key, poster) = p.poster().expect("poster");
    assert_eq!((key, poster.chunk.as_deref()), ("poster", Some("poster.webp")));

    let plan = p.frame();
    assert_eq!(plan.passes.iter().map(|pass| pass.node_id.as_str()).collect::<Vec<_>>(), ["bg", "fg"]);
    assert_eq!(num(plan, "fg", "bands"), 10.0, "the config's tuned value");
    assert_eq!(value(plan, "bg", "ink"), &json!("#b9eaa3"), "the config's colour role");
    assert_eq!(state(plan, "bg", "water"), Some("calm"), "the config's layer state");
    assert_eq!(num(plan, "bg", "stir"), 0.0, "arrived at once");
    let fg = plan.pass("fg").expect("fg");
    assert_eq!(fg.resolved_slots.get("headline"), Some(&json!({"kind": "text", "text": "Harbor at dusk"})));
}

#[test]
fn params_are_held_to_their_sweet_spot_unless_the_host_opts_out() {
    let mut p = player();
    assert_eq!(p.set_param("bands", json!(30)), Ok(json!(14)));
    assert_eq!(p.set_param("bands", json!(2.4)), Ok(json!(6)));
    assert_eq!(p.set_param("bands", json!(9.4)), Ok(json!(9)), "on the dial's step");
    assert_eq!(p.set_param("wake", json!(0.3)), Ok(json!(0.22)));
    assert_eq!(p.set_param("shape", json!("rings")), Ok(json!("rings")));
    assert_eq!(kind(p.set_param("shape", json!("stars"))), ErrorKind::InvalidValue);
    assert_eq!(kind(p.set_param("bands", json!("many"))), ErrorKind::InvalidValue);
    assert_eq!(kind(p.set_param("tilt", json!(1))), ErrorKind::UnknownId, "only public params");
    assert_eq!(num(p.frame(), "fg", "bands"), 9.0);

    // What the host sets shows over scenes; clearing it lets the scene through.
    let cut = SceneTransitionRequest { mode: "cut".to_owned(), ..SceneTransitionRequest::default() };
    p.go_to_scene("dawn", Some(&cut)).expect("dawn");
    assert_eq!(num(p.frame(), "fg", "bands"), 9.0);
    p.clear_param("bands").expect("clear");
    assert_eq!(num(p.frame(), "fg", "bands"), 6.0);

    let open = PlayerOptions { sweet_guard: false, ..PlayerOptions::default() };
    let mut p = Player::from_json(&bundle().to_string(), open).expect("player");
    assert_eq!(p.set_param("bands", json!(30)), Ok(json!(24)), "the dial's own max still holds");
    assert_eq!(p.set_param("wake", json!(0.3)), Ok(json!(0.3)));
}

#[test]
fn roles_and_slots() {
    let mut p = player();
    assert_eq!(p.set_role("accent", " #C8F0E0"), Ok("#c8f0e0".to_owned()));
    assert_eq!(value(p.frame(), "fg", "top"), &json!("#c8f0e0"), "a lock only keeps rolls off");
    assert_eq!(kind(p.set_role("accent", "teal")), ErrorKind::InvalidValue);
    assert_eq!(kind(p.set_role("accent", "c8f0e0")), ErrorKind::InvalidValue, "a colour starts with #");
    assert_eq!(kind(p.set_role("chrome", "#000000")), ErrorKind::UnknownId);

    p.set_slot("headline", &SlotInputValue::Text { text: "Night river".to_owned() }).expect("text");
    let plan = p.frame();
    let fg = plan.pass("fg").expect("fg");
    assert_eq!(fg.resolved_slots.get("headline"), Some(&json!({"kind": "text", "text": "Night river"})));
    p.set_slot("headline", &SlotInputValue::Clear).expect("clear");
    assert!(p.frame().pass("fg").expect("fg").resolved_slots.get("headline").is_none());
    assert_eq!(kind(p.set_slot("byline", &SlotInputValue::Clear)), ErrorKind::UnknownId);
}

#[test]
fn scenes_states_cues_and_drivers_report_events() {
    let mut p = player();
    p.frame();

    // The config's transition: linear over 1 s.
    p.go_to_scene("dusk", None).expect("dusk");
    p.advance(0.25);
    p.advance(0.25);
    let plan = p.frame();
    assert_eq!(plan.transition.as_ref().map(|t| t.progress), Some(0.5));
    assert_eq!(num(plan, "bg", "tilt"), 58.5);
    assert_eq!(p.take_events(), [PlayerEvent::Scene { id: "dusk".to_owned() }]);
    assert!(p.take_events().is_empty(), "taken once");

    assert_eq!(p.fire_cue("lift"), Ok(true));
    p.advance(0.25);
    assert_eq!(state(p.frame(), "fg", "motion"), Some("raised"));
    assert_eq!(p.take_events(), [PlayerEvent::Cue { id: "lift".to_owned(), source: CueSource::Host }]);

    p.set_states(&[("motion", "calm"), ("water", "stirred")]).expect("states");
    let plan = p.frame();
    assert_eq!((state(plan, "fg", "motion"), state(plan, "bg", "water")), (Some("calm"), Some("stirred")));
    assert_eq!(kind(p.set_states(&[("water", "boiling")])), ErrorKind::UnknownId);

    p.set_driver("progress", 0.25).expect("driver");
    assert!(p.take_events().is_empty());
    p.set_driver("progress", 0.75).expect("driver");
    assert_eq!(
        p.take_events(),
        [
            PlayerEvent::Cue { id: "halfway".to_owned(), source: CueSource::Crossing },
            PlayerEvent::Scene { id: "dusk".to_owned() }
        ]
    );
    // tide's own scroll input takes a driver of that name.
    p.set_driver("scroll", 1.0).expect("scroll");
    assert_eq!(state(p.frame(), "fg", "page"), Some("steep"));

    assert_eq!(kind(p.set_driver("nothing", 0.5)), ErrorKind::UnknownId);
    assert_eq!(kind(p.set_driver("progress", f64::NAN)), ErrorKind::InvalidValue);
    assert_eq!(kind(p.fire_cue("nope")), ErrorKind::UnknownId);
    assert_eq!(kind(p.go_to_scene("nowhere", None)), ErrorKind::UnknownId);
    assert_eq!(p.active_scene(), Some("dusk"));

    let spring = SceneTransitionRequest { duration_secs: 0.5, curve: Curve::Spring { bounce: 0.15 }, mode: "auto".to_owned() };
    p.go_to_scene("dawn", Some(&spring)).expect("dawn");
    assert_eq!(p.active_scene(), Some("dawn"));
}

#[test]
fn rolls_are_seeded_applied_and_leave_locks() {
    let roll = || {
        let mut p = player();
        let rolls = p.roll(None, RollMode::SweetOnly);
        let bands = num(p.frame(), "fg", "bands");
        (rolls, bands, p.snapshot())
    };
    let (rolls, bands, snapshot) = roll();
    assert_eq!(roll().0, rolls, "the bundle's seed rolls the same values every time");
    let fg = rolls.iter().find(|r| r.node == "fg").expect("fg");
    assert_eq!(fg.result.skipped.get("top").map(String::as_str), Some("locked"));
    assert_eq!(Some(bands), fg.result.values["bands"].as_f64(), "applied");
    assert!((6.0..=14.0).contains(&bands));
    assert_eq!(snapshot["seed"], json!("story-104"));
    assert_eq!(snapshot["skinHash"], json!("skin-under-test"));
    assert!(snapshot["diceLedger"]["fg"]["bands"].is_object());
    assert_eq!(snapshot["passes"].as_array().map(Vec::len), Some(2));

    let mut p = player();
    let other = p.roll(Some("story-105"), RollMode::SweetOnly);
    assert_ne!(other, rolls);
    assert_eq!(p.seed(), "story-105");
}

#[test]
fn the_clock_is_stable_and_follows_the_lifecycle() {
    let mut p = player();
    p.advance(f64::NAN);
    p.advance(-1.0);
    p.advance(f64::INFINITY);
    assert_eq!(p.time(), 0.0, "steps that aren't finite and positive are ignored");
    p.advance(10.0);
    assert_eq!(p.time(), MAX_STEP_SECS, "a stall doesn't leap ahead");

    // A step over the cap counts as the cap, wherever it comes.
    let mut capped = player();
    for step in [0.1, 0.2, 0.3] {
        capped.advance(step);
    }
    assert_eq!(capped.time(), 0.55, "0.1 + 0.2 + 0.25");

    // Whole nanoseconds: the time is the exact sum of its steps, in any order. (Summed as f64
    // seconds, 0.1 + 0.2 is 0.30000000000000004 and ten steps of 0.1 are 0.9999999999999999.)
    let mut a = player();
    let mut b = player();
    for step in [0.1, 0.2, 0.05] {
        a.advance(step);
    }
    for step in [0.05, 0.2, 0.1] {
        b.advance(step);
    }
    assert_eq!((a.time(), b.time()), (0.35, 0.35));
    assert_eq!(a.frame(), b.frame(), "same time, same frame");
    let mut tenths = player();
    for _ in 0..10 {
        tenths.advance(0.1);
    }
    assert_eq!(tenths.time(), 1.0);
    let mut e = player();
    e.advance(0.1);
    e.advance(0.2);
    assert_eq!(e.time(), 0.3);
    let mut c = player();
    let mut d = player();
    for _ in 0..640 {
        c.advance(1.0 / 64.0);
    }
    for _ in 0..320 {
        d.advance(1.0 / 32.0);
    }
    assert_eq!((c.time(), d.time()), (10.0, 10.0));
    assert_eq!(c.frame(), d.frame());

    // A controlled clock: tide's 12 s drift loop a quarter of the way at 3 s, whatever came before.
    let mut p = player();
    p.set_time(3.0);
    assert_eq!(num(p.frame(), "fg", "phase"), 0.25);
    p.set_time(36_003.0);
    assert_eq!(num(p.frame(), "fg", "phase"), 0.25, "ten hours on");

    // Paused: states and ambient motion hold, but a scene transition the host asks for lands.
    let mut p = player();
    p.set_time(3.0);
    p.frame();
    p.pause();
    assert!(!p.is_playing());
    p.go_to_scene("dusk", None).expect("dusk");
    for _ in 0..8 {
        p.advance(0.25);
    }
    let plan = p.frame();
    assert_eq!(num(plan, "fg", "phase"), 0.25, "the drift loop held");
    assert_eq!(num(plan, "bg", "tilt"), 70.0, "the transition landed");
    assert_eq!(plan.frame_uniforms.ambient_secs, 3.0);
    assert_eq!(plan.frame_uniforms.cue_secs, 3.0);
    assert_eq!(plan.frame_uniforms.transition_secs, 5.0);
    assert!((plan.frame_uniforms.since_last_input_secs - 2.0).abs() < 1e-12);
    p.play();
    p.advance(0.25);
    assert_eq!(p.frame().frame_uniforms.cue_secs, 3.25);

    // Calm: ambient motion stops and transitions land at once; states still apply.
    p.set_calm(true);
    p.advance(0.25);
    let plan = p.frame();
    assert_eq!(plan.frame_uniforms.ambient_secs, 3.25);
    assert!(plan.frame_uniforms.calm);
    p.go_to_scene("dawn", None).expect("dawn");
    assert!(p.frame().transition.is_none());
    assert_eq!(num(p.last_frame().expect("frame"), "fg", "bands"), 6.0);
}

#[test]
fn frame_rates_follow_what_moves() {
    let mut p = player();
    assert_eq!(p.frame_rate(), FrameRate::Interactive, "nothing drawn yet");
    p.frame();
    assert_eq!(p.frame_rate(), FrameRate::Ambient, "tide's drift loop runs");
    p.pause();
    assert_eq!(p.frame_rate(), FrameRate::Interactive, "an input the last frame hasn't shown");
    p.frame();
    assert_eq!(p.frame_rate(), FrameRate::Idle, "paused with nothing in flight");
    assert_eq!(FrameRate::Idle.hz(), 0);

    p.go_to_scene("dusk", None).expect("dusk");
    p.frame();
    assert_eq!(p.frame_rate(), FrameRate::Interactive, "a scene transition");
    p.advance(0.25);
    p.advance(0.25);
    p.advance(0.25);
    p.advance(0.25);
    p.frame();
    assert_eq!(p.frame_rate(), FrameRate::Idle);

    p.set_driver("progress", 0.1).expect("lands at once");
    p.frame();
    assert_eq!(p.frame_rate(), FrameRate::Idle);
    p.set_driver("progress", 0.4).expect("filtered");
    p.frame();
    assert_eq!(p.frame_rate(), FrameRate::Interactive, "a driver following its lag filter");
    assert_eq!(FrameRate::Interactive.hz(), 120);
}

#[test]
fn surfaces_hold_the_scale_and_keep_physical_size() {
    let mut p = player();
    p.set_surface(390.0, 844.0, 3.0, Some(0.2));
    let s = p.surface();
    assert_eq!((s.width, s.height, s.backing_scale), (390.0, 844.0, 2.0));
    assert_eq!(s.mm_per_px, Some(0.1), "0.2 mm per point at 2 pixels per point");
    assert_eq!(p.drawable_size(), (780, 1688));
    let plan = p.frame();
    assert_eq!((plan.frame_uniforms.backing_scale, plan.frame_uniforms.mm_per_px), (2.0, Some(0.1)));

    p.set_surface(f64::NAN, -1.0, 0.0, Some(f64::NAN));
    let s = p.surface();
    assert_eq!((s.width, s.height, s.backing_scale, s.mm_per_px), (0.0, 0.0, 1.0, None));

    let roomy = PlayerOptions { max_scale: 3.0, ..PlayerOptions::default() };
    let mut p = Player::from_json(&bundle().to_string(), roomy).expect("player");
    p.set_surface(100.0, 100.0, 3.0, None);
    assert_eq!(p.drawable_size(), (300, 300));
}

#[test]
fn packed_uniforms_are_read_from_the_last_frame() {
    let mut p = player();
    assert!(p.packed_rows("fg").is_none());
    let floats = p.frame().pass("fg").expect("fg").packed.floats.clone();
    let rows = p.packed_rows("fg").expect("fg");
    assert_eq!(rows.len(), 5, "tide's Params: 20 floats, five vec4 rows");
    assert_eq!(rows.as_flattened(), floats.as_slice());
    assert_eq!(p.packed_floats("fg"), Some(floats.as_slice()));
    assert_eq!(p.lt_dials("fg").map(<[[f32; 4]]>::len), Some(10), "one float4 per tide dial");
    assert_eq!(rows[2][1], 10.0, "bands sits at float 9");

    let mut buffer = [0.0f32; 20];
    assert_eq!(p.write_packed("fg", &mut buffer), Some(20));
    assert_eq!(&buffer[..], floats.as_slice());
    assert_eq!(p.write_packed("nobody", &mut buffer), None);

    p.set_param("bands", json!(12)).expect("bands");
    p.frame();
    assert_eq!(p.packed_rows("fg").expect("fg")[2][1], 12.0);
}

#[test]
fn bundles_that_cannot_play_are_refused() {
    let options = PlayerOptions::default();
    let mut web = bundle();
    web["runtimeClass"] = json!("web-frame");
    let refused = Player::from_json(&web.to_string(), options).expect_err("web-frame");
    assert_eq!((refused.kind, refused.kind.code()), (ErrorKind::UnsupportedRuntime, 2));

    let mut open = bundle();
    open["skin"]["document"]["nodes"][0]["module"] = json!("missing-wgsl");
    let refused = Player::from_json(&open.to_string(), options).expect_err("not closed");
    assert_eq!(refused.kind, ErrorKind::InvalidBundle);
    assert!(refused.message.contains("missing-wgsl"), "{}", refused.message);

    let mut scripted = bundle();
    scripted["baked"]["assets"]["boot"] = json!({"mimeType": "text/javascript", "hash": "h", "chunk": "boot.js"});
    assert_eq!(Player::from_json(&scripted.to_string(), options).expect_err("script").kind, ErrorKind::InvalidBundle);

    let zip = Player::from_bytes(b"PK\x03\x04rest-of-a-zip", options).expect_err("zip");
    assert_eq!(zip.kind, ErrorKind::UnsupportedContainer);
    assert_eq!(Player::from_bytes(&[0xff, 0xfe], options).expect_err("bytes").kind, ErrorKind::InvalidBundle);
    assert_eq!(Player::from_json("{", options).expect_err("json").kind, ErrorKind::InvalidBundle);
    assert_eq!(Player::from_json("{\"hello\": 1}", options).expect_err("shape").kind, ErrorKind::InvalidBundle);
    assert!(Player::from_bytes(bundle().to_string().as_bytes(), options).is_ok());
}

#[test]
fn a_render_bundle_plays_as_written() {
    let published = json!({
        "schema": "render-bundle/v2",
        "document": document(),
        "modules": {"tide-wgsl": manifest("tide-wgsl"), "currents-wgsl": manifest("currents-wgsl")},
        "shaders": {"tide-wgsl": {"targets": {"wgsl": compiled("shader.wgsl")}, "entry_points": ["vs_main", "fs_main"]}}
    });
    let mut p = Player::from_json(&published.to_string(), PlayerOptions::default()).expect("render bundle");
    assert_eq!((p.runtime_class(), p.skin_hash()), ("sandboxed-gpu", None));
    assert!(p.published().is_some() && p.dotwork().is_none() && p.poster().is_none());
    assert_eq!(p.shader("tide-wgsl").and_then(|s| s.targets.wgsl.as_deref()), Some(compiled("shader.wgsl").as_str()));
    let plan = p.frame();
    assert_eq!(num(plan, "fg", "bands"), 9.0, "tide's default: no config");
    assert_eq!(value(plan, "bg", "ink"), &json!("#a3d5ea"), "cyan-wake");
    assert_eq!(p.set_param("bands", json!(11)), Ok(json!(11)));

    let mut missing = published;
    missing["modules"].as_object_mut().expect("modules").remove("currents-wgsl");
    let refused = Player::from_json(&missing.to_string(), PlayerOptions::default()).expect_err("missing module");
    assert_eq!(refused.kind, ErrorKind::InvalidBundle);
}

/// [`bundle`] with two bindings on the built-in aspect driver: currents' pool takes the view's ratio
/// as it is, and its lens eases across ratios 0.5 to 2.5.
fn framing() -> Value {
    let mut b = bundle();
    let drivers = b["skin"]["document"]["drivers"].as_array_mut().expect("drivers");
    drivers.push(json!({"id": "pool-follows-aspect", "driver": "aspect", "kind": "scalar",
                        "target": {"node": "bg", "param": "pool"}}));
    drivers.push(json!({"id": "lens-follows-aspect", "driver": "aspect", "kind": "scalar",
                        "target": {"node": "bg", "param": "fov"}, "input_range": [0.5, 2.5], "output_range": [20, 60],
                        "curve": "linear", "filter": {"filter": "lag", "attack_secs": 0.4, "release_secs": 0.4}}));
    b
}

fn framing_player() -> Player {
    Player::from_json(&framing().to_string(), PlayerOptions::default()).expect("player")
}

#[test]
fn the_surface_sets_the_aspect_driver() {
    let mut p = framing_player();
    p.pause();
    p.frame();

    // Portrait on a 3x screen (held to 2x), 0.2 mm per point: below pool's own min and the lens
    // binding's range, landing at once.
    p.set_surface(400.0, 1000.0, 3.0, Some(0.2));
    assert_eq!(p.driver_value(ASPECT_DRIVER), Some(0.4));
    let plan = p.frame();
    assert_eq!((num(plan, "bg", "pool"), num(plan, "bg", "fov")), (0.8, 20.0));

    // Rotated to landscape: `halfway` (at progress 0.5) stays put, the lens eases.
    p.advance(0.25);
    p.set_surface(1500.0, 1000.0, 3.0, Some(0.2));
    assert_eq!(p.driver_value(ASPECT_DRIVER), Some(1.5));
    assert!(p.take_events().is_empty(), "aspect isn't progress through the piece");
    p.advance(0.2);
    let plan = p.frame();
    assert_eq!(num(plan, "bg", "pool"), 1.5, "the ratio itself, above 1");
    assert_eq!(num(plan, "bg", "fov"), 28.0, "40 - 20/sqrt(e) half a lag on, on the dial's 0.5 step");
    assert_eq!(plan.active_scene, None);
    assert_eq!(p.frame_rate(), FrameRate::Interactive, "the lens is still easing");
    for _ in 0..40 {
        p.advance(0.25);
    }
    assert_eq!(num(p.frame(), "bg", "fov"), 40.0);
    assert_eq!(p.frame_rate(), FrameRate::Idle, "paused and landed");

    // A new backing scale keeps the ratio, so no knob moves, and millimetres per point stay physical.
    let before = p.frame().passes.clone();
    p.set_surface(1500.0, 1000.0, 1.0, Some(0.2));
    let plan = p.frame();
    assert_eq!(plan.passes, before);
    assert_eq!((plan.frame_uniforms.backing_scale, plan.frame_uniforms.mm_per_px), (1.0, Some(0.2)));
    let mm = p.surface().mm_per_point().expect("a physical scale");
    assert!((mm - 0.2).abs() < 1e-12, "{mm} mm per point");

    // A view with no height has no ratio: the driver and the knobs stay, every uniform finite.
    p.set_surface(3000.0, 0.0, 1.0, Some(0.2));
    assert_eq!(p.driver_value(ASPECT_DRIVER), Some(1.5));
    assert_eq!(p.drawable_size(), (3000, 0));
    let plan = p.frame();
    assert_eq!(plan.passes, before);
    assert!(plan.passes.iter().all(|pass| pass.packed.floats.iter().all(|f| f.is_finite())));

    // Only the surface sets it.
    assert_eq!(kind(p.set_driver(ASPECT_DRIVER, 2.0)), ErrorKind::InvalidValue);
    assert_eq!(p.driver_value(ASPECT_DRIVER), Some(1.5));
}

const STEP: f64 = 0.05;

fn spring() -> SceneTransitionRequest {
    SceneTransitionRequest { duration_secs: 0.8, curve: Curve::Spring { bounce: 0.15 }, mode: "auto".to_owned() }
}

/// One call a host makes.
type HostCall = fn(&mut Player);

/// The host's controls, each at a step of [`STEP`] seconds: a portrait view; a spring to dusk,
/// interrupted by one to dawn; a driver crossing `halfway` (dusk again, Smooth, interrupting); a
/// rotation; a tap; a roll; scroll; a pause and a resume.
fn script() -> [(u32, HostCall); 10] {
    [
        (4, |p: &mut Player| p.set_surface(400.0, 1000.0, 2.0, Some(0.2))),
        (10, |p: &mut Player| p.go_to_scene("dusk", Some(&spring())).expect("dusk")),
        (18, |p: &mut Player| p.go_to_scene("dawn", Some(&spring())).expect("dawn")),
        (24, |p: &mut Player| p.set_driver("progress", 0.75).expect("progress")),
        (25, |p: &mut Player| p.set_surface(1500.0, 1000.0, 2.0, Some(0.2))),
        (28, |p: &mut Player| assert_eq!(p.fire_cue("lift"), Ok(true))),
        (32, |p: &mut Player| {
            p.roll(Some("timeline-roll"), RollMode::SweetOnly);
        }),
        (34, |p: &mut Player| p.set_driver("scroll", 0.6).expect("scroll")),
        (40, Player::pause),
        (50, Player::play),
    ]
}

/// The script made through seeks: `set_time` to each control's time, then the control.
fn scripted() -> Player {
    let mut p = framing_player();
    for (step, control) in script() {
        p.set_time(f64::from(step) * STEP);
        control(&mut p);
    }
    p
}

#[test]
fn frames_at_controlled_times_never_depend_on_order() {
    let p = scripted();
    assert_eq!((p.kept_controls(), p.earliest_time(), p.time()), (10, 0.0, 2.5));
    let times = [0.0, 0.3, 0.6, 1.0, 1.25, 1.5, 1.65, 1.9, 2.2, 3.0, 13.0];
    let frames: Vec<FrameAt> = times.iter().map(|&t| p.render_frame_at(t).expect("frame")).collect();
    let at = |t: f64| &frames[times.iter().position(|&x| x == t).expect("a checked time")];

    // Backwards gives the same frames.
    let backwards: Vec<FrameAt> = times.iter().rev().map(|&t| p.render_frame_at(t).expect("frame")).collect();
    assert!(frames.iter().eq(backwards.iter().rev()));

    // What the frames show: the spring to dusk, interrupted by dawn, interrupted by the crossing.
    let heading = |t: f64| at(t).plan.transition.as_ref().map(|tr| tr.to_scene.as_str());
    assert_eq!((heading(0.0), at(0.0).plan.active_scene.as_deref()), (None, None));
    assert_eq!(heading(0.6), Some("dusk"));
    assert_eq!(heading(1.0), Some("dawn"));
    assert_eq!(heading(1.25), Some("dusk"));
    assert_eq!((heading(13.0), at(13.0).plan.active_scene.as_deref()), (None, Some("dusk")));
    assert_eq!(state(&at(0.6).plan, "fg", "motion"), Some("calm"));
    assert_eq!(state(&at(1.5).plan, "fg", "motion"), Some("raised"), "the tap at 1.4");
    assert!(at(1.5).plan.dice_ledger.is_empty() && !at(1.65).plan.dice_ledger.is_empty(), "the roll at 1.6");
    assert_eq!(state(&at(1.65).plan, "fg", "page"), Some("flat"));
    assert_eq!(state(&at(1.9).plan, "fg", "page"), Some("steep"), "scroll at 1.7 (layer states are live)");
    // Values still blend at 1.9: scroll's crossing of `halfway` at 1.7 started another transition to
    // dusk, and the tilt the scroll set shows just short of its value until it lands.
    let crossing = at(1.9).plan.transition.as_ref().expect("still landing at 1.9");
    assert_eq!(crossing.to_scene, "dusk");
    let tilt = num(&at(1.9).plan, "fg", "tilt");
    assert!(tilt > 0.0 && tilt < 0.6, "{tilt}: blending toward the scroll's 0.6");
    assert_eq!(num(&at(13.0).plan, "fg", "tilt"), 0.6, "landed");
    assert_eq!(num(&at(1.0).plan, "bg", "pool"), 0.8, "portrait");
    assert_eq!((num(&at(13.0).plan, "bg", "pool"), num(&at(13.0).plan, "bg", "fov")), (1.5, 40.0), "landscape");
    let clocks = |t: f64| {
        let u = &at(t).plan.frame_uniforms;
        (u.transition_secs, u.cue_secs, u.ambient_secs)
    };
    assert_eq!(clocks(2.2), (2.2, 2.0, 2.0), "paused at 2");
    assert_eq!(clocks(3.0), (3.0, 2.5, 2.5), "playing again from 2.5");
    assert!((at(3.0).plan.frame_uniforms.since_last_input_secs - 1.3).abs() < 1e-9, "scroll at 1.7 was the last input");

    // The events up to each time, with when they happened.
    let timed = |secs: f64, event: PlayerEvent| TimedEvent { secs, event };
    let scene = |id: &str| PlayerEvent::Scene { id: id.to_owned() };
    let all = [
        timed(0.5, scene("dusk")),
        timed(0.9, scene("dawn")),
        timed(1.2, PlayerEvent::Cue { id: "halfway".to_owned(), source: CueSource::Crossing }),
        timed(1.2, scene("dusk")),
        timed(1.4, PlayerEvent::Cue { id: "lift".to_owned(), source: CueSource::Host }),
        // A cue's at_progress fires on any driver crossing it: scroll's first value, 0.6, crosses 0.5.
        timed(1.7, PlayerEvent::Cue { id: "halfway".to_owned(), source: CueSource::Crossing }),
        timed(1.7, scene("dusk")),
    ];
    assert_eq!(at(13.0).events, all);
    assert_eq!(at(1.0).events, all[..2]);
    assert!(at(13.0).events_after(1.0).eq(&all[2..]));

    // Seeking in any order, then drawing, shows the same frames and uniforms; so does rendering after
    // a seek, which goes on from the seek's replay when it can.
    let mut q = p.clone();
    q.take_events();
    let mut seen: Vec<(f64, Vec<[f32; 4]>)> = Vec::new();
    for t in [13.0, 0.6, 3.0, 1.0, 0.0, 1.9, 1.25, 2.2, 0.3, 13.0, 1.65, 1.5, 1.0, 0.6] {
        q.set_time(t);
        assert_eq!(q.time(), t);
        let expected = at(t);
        assert_eq!(&q.render_frame_at(t).expect("frame"), expected, "rendered at {t} after seeking there");
        assert_eq!(q.frame(), &expected.plan, "drawn after seeking to {t}");
        for node in ["fg", "bg"] {
            assert_eq!(q.packed_floats(node), expected.plan.packed_floats(node), "{node} at {t}");
        }
        let dials = q.lt_dials("fg").expect("fg").to_vec();
        match seen.iter().find(|(s, _)| *s == t) {
            Some((_, first)) => assert_eq!(&dials, first, "FlatDials at {t} again"),
            None => seen.push((t, dials)),
        }
    }
    assert_eq!(q.kept_controls(), 10, "seeking keeps every control");

    // Seeking back reports nothing; seeking forward reports what it passes.
    q.take_events();
    q.set_time(0.6);
    assert!(q.take_events().is_empty());
    q.set_time(1.3);
    assert_eq!(q.take_events(), [all[1].event.clone(), all[2].event.clone(), all[3].event.clone()]);

    // A host drawing every step, making each control as its step comes, shows the same frames and
    // hears the same events.
    let script = script();
    let mut live = framing_player();
    let mut last = 0.0;
    for step in 1..=60u32 {
        live.advance(STEP);
        for (_, control) in script.iter().filter(|(when, _)| *when == step) {
            control(&mut live);
        }
        let t = live.time();
        let expected = p.render_frame_at(t).expect("frame");
        assert_eq!(live.frame(), &expected.plan, "step {step}, {t} s");
        let events: Vec<PlayerEvent> = expected.events_after(last).map(|e| e.event.clone()).collect();
        assert_eq!(live.take_events(), events, "events by {t} s");
        last = t;
    }
}

#[test]
fn a_bounded_history_keeps_flat_memory_and_the_same_frames() {
    let bounded = PlayerOptions { history_secs: Some(1.0), ..PlayerOptions::default() };
    let mut p = Player::from_json(&bundle().to_string(), bounded).expect("player");
    let mut everything = player();
    for step in 0..40u32 {
        let progress = f64::from(step % 10) / 10.0;
        for q in [&mut p, &mut everything] {
            q.set_driver("progress", progress).expect("progress");
            q.advance(0.25);
        }
    }
    assert_eq!((p.time(), everything.time()), (10.0, 10.0));
    assert_eq!(p.kept_controls(), 4, "the last second's controls: 9, 9.25, 9.5 and 9.75");
    assert_eq!(everything.kept_controls(), 40);
    assert_eq!(p.earliest_time(), 8.75, "the last control folded into the start");

    // Within the history the frames are those of a player that kept everything.
    for t in [8.75, 9.1, 9.5, 10.0, 12.0] {
        let frame = p.render_frame_at(t).expect("within the history");
        assert_eq!(frame.plan, everything.render_frame_at(t).expect("frame").plan, "at {t}");
    }
    let mut q = p.clone();
    q.set_time(9.5);
    assert_eq!(q.frame(), &p.render_frame_at(9.5).expect("frame").plan);
    assert_eq!(p.frame(), everything.frame(), "and the live frame");

    // Before it, or not a time, is refused; a seek there goes to its start.
    for t in [8.0, -1.0, f64::NAN, f64::INFINITY] {
        assert_eq!(kind(p.render_frame_at(t)), ErrorKind::InvalidValue, "{t}");
    }
    q.set_time(0.0);
    assert_eq!(q.time(), 8.75);
}

/// [`bundle`] with media: an image slot falling back to a chunked photo, a sky only dusk needs, an
/// inline grain texture the bundle asks to load up front, and tide's SPIR-V as a binary asset.
fn media_bundle() -> Value {
    let mut b = bundle();
    b["skin"]["slots"].as_array_mut().expect("slots").push(json!(
        {"id": "photo", "kind": "image", "target": {"node": "fg", "port": "photo"}, "fallback": "photo-default"}
    ));
    let assets = b["baked"]["assets"].as_object_mut().expect("assets");
    assets.insert(
        "photo-default".to_owned(),
        json!({"mimeType": "image/webp", "hash": "photo-hash", "chunk": "assets/photo-hash.webp", "bytes": 48213}),
    );
    assets.insert(
        "night-sky".to_owned(),
        json!({"mimeType": "image/webp", "hash": "night-hash", "chunk": "assets/night-hash.webp", "scene": "dusk"}),
    );
    assets.insert(
        "grain".to_owned(),
        json!({"mimeType": "image/png", "hash": "grain-hash", "dataBase64": "iVBORw0KGgo=", "preload": "all"}),
    );
    assets.insert(
        "tide-spirv".to_owned(),
        json!({"mimeType": "application/spirv", "hash": "spirv-hash", "chunk": "assets/spirv-hash.spv", "bytes": 4096}),
    );
    b["baked"]["shaders"]["tide-wgsl"]["targets"]["spirv"] = json!({"asset": "tide-spirv", "words": 1024});
    b
}

#[test]
fn media_lists_what_each_asset_is_for_and_when_to_load_it() {
    let mut p = Player::from_json(&media_bundle().to_string(), PlayerOptions::default()).expect("player");
    let fg = p.frame().pass("fg").expect("fg").clone();
    assert_eq!(fg.resolved_slots.get("photo"), Some(&json!({"kind": "asset", "hash": "photo-hash"})), "the fallback");

    let media = p.media();
    let summary: Vec<_> = media.iter().map(|a| (a.key, a.bytes, a.preload.clone(), a.uses.clone())).collect();
    assert_eq!(
        summary,
        [
            ("grain", Some(8), Preload::All, vec![]),
            ("night-sky", None, Preload::Lazy, vec![]),
            ("photo-default", Some(48213), Preload::Initial, vec![AssetUse::Slot("photo".to_owned())]),
            ("poster", None, Preload::Initial, vec![AssetUse::Poster]),
            ("tide-spirv", Some(4096), Preload::Initial, vec![AssetUse::Shader("tide-wgsl".to_owned())]),
        ]
    );
    let night = &media[1];
    assert_eq!(
        (night.scene, night.chunk, night.hash, night.data_base64, night.mime_type),
        (Some("dusk"), Some("assets/night-hash.webp"), Some("night-hash"), None, "image/webp")
    );
    assert_eq!(media[0].data_base64, Some("iVBORw0KGgo="));
    assert_eq!(
        media[0].to_value(),
        json!({"key": "grain", "mimeType": "image/png", "hash": "grain-hash", "chunk": null, "inline": true,
               "bytes": 8, "preload": "all", "scene": null, "uses": []})
    );
    assert_eq!(media[2].to_value()["uses"], json!([{"use": "slot", "slot": "photo"}]));
    assert_eq!(media[4].to_value()["uses"], json!([{"use": "shader", "module": "tide-wgsl"}]));

    // Starting at dusk, the sky is wanted for the first frame.
    let mut at_dusk = media_bundle();
    at_dusk["config"]["scene"] = json!("dusk");
    let p = Player::from_json(&at_dusk.to_string(), PlayerOptions::default()).expect("player");
    assert_eq!(p.active_scene(), Some("dusk"));
    let preload: Vec<Preload> = p.media().into_iter().map(|a| a.preload).collect();
    assert_eq!(preload, [Preload::All, Preload::Initial, Preload::Initial, Preload::Initial, Preload::Initial]);

    // A config filling the slot by content hash: the sky fills it, the fallback is no longer used.
    let mut filled = media_bundle();
    filled["config"]["slots"] = json!({"photo": {"kind": "asset", "hash": "night-hash"}});
    let mut p = Player::from_json(&filled.to_string(), PlayerOptions::default()).expect("player");
    let fg = p.frame().pass("fg").expect("fg").clone();
    assert_eq!(fg.resolved_slots.get("photo"), Some(&json!({"kind": "asset", "hash": "night-hash"})));
    let uses: Vec<_> =
        p.media().into_iter().map(|a| (a.key, a.uses, a.preload)).filter(|(key, ..)| key.contains('-')).collect();
    assert_eq!(
        uses,
        [
            ("night-sky", vec![AssetUse::Slot("photo".to_owned())], Preload::Initial),
            ("photo-default", vec![], Preload::Initial),
            ("tide-spirv", vec![AssetUse::Shader("tide-wgsl".to_owned())], Preload::Initial),
        ]
    );

    // A render-bundle/v2: inline assets by key, its poster and slot_assets.
    let published = json!({
        "schema": "render-bundle/v2",
        "document": document(),
        "modules": {"tide-wgsl": manifest("tide-wgsl"), "currents-wgsl": manifest("currents-wgsl")},
        "shaders": {"tide-wgsl": {"targets": {"wgsl": compiled("shader.wgsl")}, "entry_points": ["vs_main", "fs_main"]}},
        "assets": {
            "cover": {"mime_type": "image/png", "data_base64": "iVBORw0KGgo="},
            "photo-default": {"mime_type": "image/webp", "data_base64": "UklGRg=="}
        },
        "slot_assets": {"photo": "photo-default"},
        "poster": "cover"
    });
    let p = Player::from_json(&published.to_string(), PlayerOptions::default()).expect("render bundle");
    let summary: Vec<_> = p.media().into_iter().map(|a| (a.key, a.hash, a.bytes, a.preload, a.uses)).collect();
    assert_eq!(
        summary,
        [
            ("cover", None, Some(8), Preload::Initial, vec![AssetUse::Poster]),
            ("photo-default", None, Some(4), Preload::Initial, vec![AssetUse::Slot("photo".to_owned())]),
        ]
    );
}

#[test]
fn players_can_move_between_threads() {
    fn assert_send<T: Send>() {}
    assert_send::<Player>();
    let mut p = player();
    let handle = std::thread::spawn(move || {
        p.advance(0.25);
        num(p.frame(), "fg", "bands")
    });
    assert_eq!(handle.join().expect("thread"), 10.0);
}

/// Dependency names in a manifest's `[dependencies]` table.
fn normal_dependencies(manifest: &str) -> Vec<String> {
    let mut names = Vec::new();
    let mut inside = false;
    for line in manifest.lines().map(str::trim) {
        if line.starts_with('[') {
            inside = line == "[dependencies]";
            continue;
        }
        if inside && !line.is_empty() && !line.starts_with('#') {
            if let Some((name, _)) = line.split_once(['=', '.']) {
                names.push(name.trim().to_owned());
            }
        }
    }
    names
}

#[test]
fn the_player_links_only_pure_crates() {
    let root = env!("CARGO_MANIFEST_DIR");
    let player = normal_dependencies(&read(&format!("{root}/Cargo.toml")));
    assert_eq!(player, ["dotwork-schema", "dotwork-eval", "serde_json"]);
    // Below it, only pure crates: dotwork-eval over dotwork-core (its spring kernel) and
    // dotwork-schema, and dotwork-core over serde alone. No shader compiler, GPU API, renderer,
    // studio, export or Brushwork code.
    let allowed: [(&str, &[&str]); 3] = [
        ("dotwork-eval", &["dotwork-core", "dotwork-schema", "serde", "serde_json"]),
        ("dotwork-schema", &["dotwork-core", "serde", "serde_json"]),
        ("dotwork-core", &["serde", "serde_json"]),
    ];
    for (crate_dir, may) in allowed {
        for dep in normal_dependencies(&read(&format!("{root}/../{crate_dir}/Cargo.toml"))) {
            assert!(may.contains(&dep.as_str()), "{crate_dir} depends on {dep}");
        }
    }
}
