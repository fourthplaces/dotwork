//! The native hot path through the player's public API ([`Player::open_frame_plan`],
//! [`Player::eval_frame_into`]) on package skins as the export pipeline bakes them
//! (tests/recipe/mod.rs): the shipped Currents package (one `live` pass whose shader carries the
//! shader stage's pass record), and a recipe with a `prepare` pass, a half-scale feedback pass and
//! a full-size pass that samples it. What the recipe says drives the plan: live order, scale,
//! format, colour space, feedback policy and what each input samples; the arena gets each pass's
//! frame record and params, the params equal the canonical frame's bit for bit, and feedback
//! clears, resamples and restarts as the surface and clock move. Then the refusals: a shader baked
//! for another pass, an input the recipe doesn't feed, an unreadable recipe or layout, a pass the
//! native plan can't draw, and device arguments no device has.

#![forbid(unsafe_code)]

mod recipe;

use dotwork_runtime::player::{
    ErrorKind, FeedbackFrame, FeedbackSpec, FrameRecord, InputSource, OnResize, ParamPacking, PassColorSpace, PassFormat,
    PassInput, PassLayout, PassSpec, PassWrite, Player, PlayerError, PlayerOptions, DEFAULT_OFFSET_ALIGNMENT,
    FEEDBACK_INPUT, FRAME_RECORD_BYTES,
};
use recipe::{binding_map, currents_bundle, floats, harbor_bundle, packed_layout};
use serde_json::{json, Value};

fn load(bundle: &Value) -> Result<Player, PlayerError> {
    Player::from_json(&bundle.to_string(), PlayerOptions::default())
}

fn player(bundle: &Value) -> Player {
    load(bundle).expect("player")
}

fn layouts(p: &Player) -> Vec<PassLayout> {
    p.frame_plan().expect("the hot path is open").layouts().cloned().collect()
}

/// One hot-path frame, then the canonical frame at the same clock: each pass's params in the arena
/// equal the canonical packed params of its node, bit for bit.
fn draw(p: &mut Player, arena: &mut [u8]) -> Vec<PassWrite> {
    let writes = p.eval_frame_into(arena).expect("frame").passes.to_vec();
    p.frame();
    let layouts = layouts(p);
    assert_eq!(layouts.len(), writes.len());
    for (layout, write) in layouts.iter().zip(&writes) {
        assert_eq!((&write.frame, &write.params), (&layout.frame, &layout.params), "pass {}", layout.spec.id);
        let node = layout.spec.node.as_str();
        let got = floats(&arena[write.params.clone()]);
        let want: Vec<f32> = match layout.spec.packing {
            ParamPacking::Std140 => p.packed_floats(node).expect(node).to_vec(),
            ParamPacking::Float4PerDial => p.lt_dials(node).expect(node).as_flattened().to_vec(),
        };
        assert_eq!(got.len(), want.len(), "pass {}", layout.spec.id);
        for (i, (g, w)) in got.iter().zip(&want).enumerate() {
            assert_eq!(g.to_bits(), w.to_bits(), "pass {} float {i}: hot {g}, canonical {w}", layout.spec.id);
        }
    }
    writes
}

/// The record a pass at `scale` gets on a 2x surface at 0.2 mm per point, on a y-down device.
fn record(pixels: [u32; 2], scale: f64, ambient: f32, since_input: f32, calm: bool, frame_index: u32) -> FrameRecord {
    FrameRecord {
        resolution: [pixels[0] as f32, pixels[1] as f32],
        backing_scale: 2.0,
        mm_per_px: (0.2 / 2.0 / scale) as f32,
        ambient_secs: ambient,
        cue_secs: since_input,
        transition_secs: 0.0,
        calm: if calm { 1.0 } else { 0.0 },
        aspect: (f64::from(pixels[0]) / f64::from(pixels[1])) as f32,
        y_sign: -1.0,
        frame_index,
    }
}

fn written_record(arena: &[u8], write: &PassWrite) -> FrameRecord {
    let bytes = <&[u8; FRAME_RECORD_BYTES]>::try_from(&arena[write.frame.clone()]).expect("a 48-byte record");
    let read = FrameRecord::from_bytes(bytes);
    assert_eq!(bytes, &read.to_bytes(), "the record reads back as written");
    read
}

fn feedback(clear: bool, resample: bool) -> Option<FeedbackFrame> {
    Some(FeedbackFrame { clear, resample, warmup_frames: 30 })
}

#[test]
fn the_currents_package_opens_its_hot_path() {
    let mut p = player(&currents_bundle());
    let passes = p.frame_passes().expect("Currents' recipe draws").to_vec();
    let main = PassSpec {
        id: "main".into(),
        node: "currents".into(),
        output: "out".into(),
        shader: Some("currents-wgsl".into()),
        packing: ParamPacking::Std140,
        format: PassFormat::Rgba8Unorm,
        scale: 1.0,
        color_space: Some(PassColorSpace::Srgb),
        feedback: None,
        inputs: Vec::new(),
    };
    assert_eq!(passes, [main]);
    assert_eq!(p.frame_layout_bytes("currents-wgsl"), Some(FRAME_RECORD_BYTES));
    assert_eq!(p.packed_layout("currents-wgsl").map(|t| t.to_value()), Some(packed_layout("currents-wgsl")));

    p.set_surface(390.0, 844.0, 2.0, Some(0.2));
    let len = p.open_frame_plan(-1.0, DEFAULT_OFFSET_ALIGNMENT).expect("the hot path opens");
    let size = p.packed_layout("currents-wgsl").expect("layout").size;
    assert_eq!(layouts(&p)[0].frame, 0..FRAME_RECORD_BYTES);
    assert_eq!(layouts(&p)[0].params, 256..256 + size);
    assert_eq!(len, 256 + size);

    let mut arena = vec![0u8; len];
    let w = draw(&mut p, &mut arena);
    assert_eq!((w[0].pixels, w[0].feedback, w[0].params_dirty), ([780, 1688], None, true));
    assert_eq!(written_record(&arena, &w[0]), record([780, 1688], 1.0, 0.0, 0.0, false, 0));

    // A tap moves the water layer; every frame follows the canonical one.
    assert!(p.fire_cue("tap").expect("tap"));
    for _ in 0..12 {
        p.advance(0.125);
        draw(&mut p, &mut arena);
    }
}

#[test]
fn the_recipe_says_what_each_live_pass_draws() {
    let p = player(&harbor_bundle());
    let passes = p.frame_passes().expect("drawable").to_vec();
    let sim = PassSpec {
        id: "sim".into(),
        node: "sim".into(),
        output: "field".into(),
        shader: Some("sim".into()),
        packing: ParamPacking::Std140,
        format: PassFormat::Rgba16Float,
        scale: 0.5,
        color_space: Some(PassColorSpace::Linear),
        // Host policy from the recipe: the shader's pass record says only that it has feedback.
        feedback: Some(FeedbackSpec { on_resize: OnResize::Resample, warmup_frames: 30 }),
        inputs: vec![PassInput { port: FEEDBACK_INPUT.into(), texture_slot: Some(2), from: InputSource::Feedback }],
    };
    let paint = PassSpec {
        id: "paint".into(),
        node: "paint".into(),
        output: "out".into(),
        shader: Some("paint".into()),
        packing: ParamPacking::Std140,
        format: PassFormat::Rgba8Unorm,
        scale: 1.0,
        color_space: Some(PassColorSpace::Srgb),
        feedback: None,
        inputs: vec![
            PassInput { port: "image".into(), texture_slot: Some(0), from: InputSource::Slot("photo".into()) },
            PassInput {
                port: "mask".into(),
                texture_slot: Some(2),
                from: InputSource::Baked { pass: "cutout".into(), port: "out".into() },
            },
            PassInput { port: "field".into(), texture_slot: Some(3), from: InputSource::Pass { pass: 0, port: "field".into() } },
        ],
    };
    // Written paint first; drawn sim first, because paint samples it. The prepare pass isn't drawn.
    assert_eq!(passes, [sim, paint]);
    assert_eq!((p.frame_layout_bytes("sim"), p.frame_layout_bytes("paint")), (Some(48), Some(48)));
    assert_eq!(p.packed_layout("sim").map(|t| t.to_value()), Some(packed_layout("currents-wgsl")));
    assert_eq!(p.packed_layout("paint").map(|t| t.to_value()), Some(packed_layout("tide-wgsl")));
    assert!(p.frame_plan().is_none(), "nothing opens until the host asks");
}

#[test]
fn a_half_scale_feedback_pass_and_a_full_size_pass_fill_the_arena() {
    let mut p = player(&harbor_bundle());
    p.set_surface(390.0, 844.0, 2.0, Some(0.2));
    let len = p.open_frame_plan(-1.0, DEFAULT_OFFSET_ALIGNMENT).expect("open");

    // Each record and params block on its own 256-byte boundary, in drawing order.
    let at = layouts(&p);
    let sim_size = p.packed_layout("sim").expect("sim").size;
    let paint_size = p.packed_layout("paint").expect("paint").size;
    let paint_at = (256 + sim_size).next_multiple_of(256);
    assert_eq!((at[0].spec.id.as_str(), at[0].frame.clone(), at[0].params.clone()), ("sim", 0..48, 256..256 + sim_size));
    assert_eq!(
        (at[1].spec.id.as_str(), at[1].frame.clone(), at[1].params.clone()),
        ("paint", paint_at..paint_at + 48, paint_at + 256..paint_at + 256 + paint_size)
    );
    assert_eq!(len, paint_at + 256 + paint_size);

    let mut arena = vec![0u8; len];
    let mut last: Vec<Vec<u8>> = Vec::new();
    let mut frame = |p: &mut Player, arena: &mut [u8]| {
        let w = draw(p, arena);
        // `params_dirty` says exactly whether a pass's params bytes changed.
        for (i, write) in w.iter().enumerate() {
            let now = arena[write.params.clone()].to_vec();
            assert_eq!(write.params_dirty, last.get(i) != Some(&now), "pass {i}");
            if i < last.len() {
                last[i] = now;
            } else {
                last.push(now);
            }
        }
        w
    };

    // Frame 0: sim at half the drawable, paint at all of it; sim's last frame starts clear.
    let w = frame(&mut p, &mut arena);
    assert_eq!((w[0].pixels, w[1].pixels), ([390, 844], [780, 1688]));
    assert_eq!(written_record(&arena, &w[0]), record([390, 844], 0.5, 0.0, 0.0, false, 0));
    assert_eq!(written_record(&arena, &w[1]), record([780, 1688], 1.0, 0.0, 0.0, false, 0));
    assert_eq!((w[0].feedback, w[1].feedback), (feedback(true, false), None));
    assert!(w[0].params_dirty && w[1].params_dirty, "a pass's first frame is dirty");
    // paint samples sim's field at sim's own size: half its own, in mm half as fine.
    let paint = &at[1].spec;
    let InputSource::Pass { pass, .. } = &paint.inputs[2].from else { panic!("paint samples a pass's output") };
    assert_eq!(w[*pass].pixels, [w[1].pixels[0] / 2, w[1].pixels[1] / 2]);

    // Frame 1: the same size, so sim keeps its last frame; currents' params are still.
    p.advance(0.25);
    let w = frame(&mut p, &mut arena);
    assert_eq!(written_record(&arena, &w[0]), record([390, 844], 0.5, 0.25, 0.25, false, 1));
    assert_eq!(w[0].feedback, feedback(false, false));
    assert!(!w[0].params_dirty);

    // A new view size: sim resamples its last frame (its onResize), at the new half size.
    p.set_surface(300.0, 600.0, 2.0, Some(0.2));
    let w = frame(&mut p, &mut arena);
    assert_eq!((w[0].pixels, w[1].pixels), ([300, 600], [600, 1200]));
    assert_eq!(written_record(&arena, &w[0]), record([300, 600], 0.5, 0.25, 0.25, false, 2));
    assert_eq!(written_record(&arena, &w[1]), record([600, 1200], 1.0, 0.25, 0.25, false, 2));
    assert_eq!((w[0].feedback, w[1].feedback), (feedback(false, true), None));

    p.advance(0.25);
    let w = frame(&mut p, &mut arena);
    assert_eq!(w[0].feedback, feedback(false, false));

    // A seek is a cut: sim's last frame starts clear again.
    p.set_time(0.25);
    let w = frame(&mut p, &mut arena);
    assert_eq!(written_record(&arena, &w[0]), record([300, 600], 0.5, 0.25, 0.25, false, 4));
    assert_eq!(w[0].feedback, feedback(true, false));

    // A cue stirs sim's water: its params move, and the record counts from the input.
    assert!(p.fire_cue("stir").expect("stir"));
    p.advance(0.25);
    let w = frame(&mut p, &mut arena);
    assert_eq!(written_record(&arena, &w[0]), record([300, 600], 0.5, 0.5, 0.25, false, 5));
    assert!(w[0].params_dirty);
    assert_eq!(w[0].feedback, feedback(false, false));

    // Calm holds the ambient clock where it was.
    p.set_calm(true);
    p.advance(0.25);
    let w = frame(&mut p, &mut arena);
    assert_eq!(written_record(&arena, &w[0]), record([300, 600], 0.5, 0.5, 0.5, true, 6));

    // A y-up device at a 64-byte alignment: a new plan, packed closer, whose feedback starts clear.
    let len = p.open_frame_plan(1.0, 64).expect("reopen");
    let at = layouts(&p);
    assert_eq!((at[0].frame.clone(), at[0].params.start), (0..48, 64));
    assert_eq!(len, at[1].params.end);
    let mut arena = vec![0u8; len];
    let w = draw(&mut p, &mut arena);
    assert_eq!(written_record(&arena, &w[0]).y_sign, 1.0);
    assert_eq!(written_record(&arena, &w[0]).frame_index, 7);
    assert_eq!(w[0].feedback, feedback(true, false));
}

fn shaders(bundle: &mut Value) -> &mut Value {
    &mut bundle["baked"]["shaders"]
}

#[test]
fn the_shader_stage_record_is_checked_against_the_recipe() {
    let refused = |edit: &dyn Fn(&mut Value), says: &str| {
        let mut b = harbor_bundle();
        edit(shaders(&mut b));
        let mut p = player(&b);
        let e = p.frame_passes().expect_err(says).clone();
        assert_eq!(e.kind, ErrorKind::InvalidBundle, "{}", e.message);
        assert!(e.message.contains(says), "{:?} doesn't say {says:?}", e.message);
        assert_eq!(p.open_frame_plan(-1.0, DEFAULT_OFFSET_ALIGNMENT).expect_err(says), e, "opening reports it");
        assert!(p.frame_plan().is_none());
        assert_eq!(p.frame().passes.len(), 2, "the canonical frame still plays");
    };
    refused(&|s| s["sim"]["pass"]["output"]["scale"] = json!(0.25), "output scale 0.25, but the recipe says 0.5");
    refused(&|s| s["sim"]["pass"]["output"]["format"] = json!("rgba8_unorm"), "output format \"rgba8_unorm\"");
    refused(&|s| s["sim"]["pass"]["feedback"] = json!(false), "feedback false, but the recipe says true");
    refused(&|s| s["paint"]["pass"]["output"]["color_space"] = json!("linear"), "colour space \"linear\"");
    refused(&|s| s["paint"]["pass"]["output"]["id"] = json!("picture"), "output id \"picture\"");
    refused(&|s| s["paint"]["pass"] = json!("paint"), "pass record isn't an object");
    refused(
        &|s| {
            s["paint"]["binding_map"] =
                binding_map(&[("image", "image", 0), ("mask", "surface", 2), ("field", "surface", 3), ("ghost", "surface", 4)])
        },
        "samples ghost at texture slot 4, which the recipe doesn't feed",
    );
    refused(&|s| s["paint"]["packed_layout"] = packed_layout("currents-wgsl"), "packed layout doesn't fit its params");

    // What the record leaves to the recipe isn't compared, and numbers compare as numbers.
    let mut b = harbor_bundle();
    let paint = &mut shaders(&mut b)["paint"]["pass"];
    paint["output"]["scale"] = json!(1);
    paint["output"].as_object_mut().expect("output").remove("color_space");
    let p = player(&b);
    assert_eq!(p.frame_passes().expect("drawable").len(), 2);
    // A shader compiled by the binding rule alone names no input: it is the host's to fill.
    let mut b = harbor_bundle();
    let mut map = binding_map(&[("image", "image", 0), ("mask", "surface", 2), ("field", "surface", 3)]);
    map.as_array_mut().expect("list").push(json!({"group": 0, "binding": 12, "name": "extra_tex", "resource": "texture",
                                                    "slot": 5, "role": null, "input": null, "declared": true}));
    shaders(&mut b)["paint"]["binding_map"] = map;
    assert_eq!(player(&b).frame_passes().expect("drawable").len(), 2);
}

#[test]
fn bundles_that_cant_be_read_are_refused_at_load() {
    let refused = |b: &Value, says: &str| {
        let e = load(b).expect_err(says);
        assert_eq!(e.kind, ErrorKind::InvalidBundle, "{}", e.message);
        assert!(e.message.contains(says), "{:?} doesn't say {says:?}", e.message);
    };
    let mut b = harbor_bundle();
    b["skin"]["recipe"]["passes"][1]["colour"] = json!("teal");
    refused(&b, "The skin's recipe doesn't read");
    let mut b = harbor_bundle();
    b["baked"]["shaders"]["paint"]["packed_layout"] = json!({"packing": "std140", "params": []});
    refused(&b, "Shader paint: A packed layout gives its size in bytes");
    let mut b = harbor_bundle();
    b["baked"]["shaders"]["sim"]["frame_layout"]["size"] = json!(32);
    refused(&b, "Shader sim: The compiled shader's frame layout doesn't say its size is 48 bytes");
    // A module's own shader is checked against the module when the bundle loads.
    let mut b = currents_bundle();
    b["baked"]["shaders"]["currents-wgsl"]["packed_layout"] = packed_layout("tide-wgsl");
    refused(&b, "Module currents-wgsl's packed layout doesn't fit its params");
}

#[test]
fn a_live_pass_the_native_plan_cant_draw_keeps_the_hot_path_closed() {
    let mut b = harbor_bundle();
    b["skin"]["recipe"]["passes"].as_array_mut().expect("passes").push(json!({"id": "strokes", "kind": "brushwork"}));
    let mut p = player(&b);
    let e = p.frame_passes().expect_err("brushwork").clone();
    assert_eq!(e.kind, ErrorKind::UnsupportedRuntime, "{}", e.message);
    assert!(e.message.contains("Pass strokes is a brushwork pass"), "{}", e.message);
    assert_eq!(p.open_frame_plan(-1.0, DEFAULT_OFFSET_ALIGNMENT).expect_err("brushwork"), e);
    assert_eq!(p.frame().passes.len(), 2, "the canonical frame still plays");
}

#[test]
fn a_bundle_without_a_recipe_draws_a_pass_per_node() {
    let mut b = harbor_bundle();
    b["skin"].as_object_mut().expect("skin").remove("recipe");
    b["baked"]["shaders"] = json!({});
    let mut p = player(&b);
    let passes = p.frame_passes().expect("drawable").to_vec();
    assert_eq!(passes, [PassSpec::live("sim", "sim"), PassSpec::live("paint", "paint")]);
    p.set_surface(390.0, 844.0, 2.0, Some(0.2));
    let len = p.open_frame_plan(-1.0, DEFAULT_OFFSET_ALIGNMENT).expect("open");
    let mut arena = vec![0u8; len];
    let w = draw(&mut p, &mut arena);
    assert_eq!((w[0].pixels, w[1].pixels), ([780, 1688], [780, 1688]));
    assert_eq!((w[0].feedback, w[1].feedback), (None, None));
    assert_eq!(written_record(&arena, &w[0]), record([780, 1688], 1.0, 0.0, 0.0, false, 0));
}

#[test]
fn the_host_side_is_checked_before_a_byte_is_written() {
    let mut p = player(&harbor_bundle());
    p.set_surface(390.0, 844.0, 2.0, Some(0.2));
    let kind = |r: Result<usize, PlayerError>| r.expect_err("refused").kind;
    assert_eq!(p.eval_frame_into(&mut [0u8; 4096]).expect_err("not open").kind, ErrorKind::InvalidValue);
    assert_eq!(kind(p.open_frame_plan(0.5, DEFAULT_OFFSET_ALIGNMENT)), ErrorKind::InvalidValue);
    assert_eq!(kind(p.open_frame_plan(-1.0, 48)), ErrorKind::InvalidValue, "not a power of two");
    assert_eq!(kind(p.open_frame_plan(-1.0, 8)), ErrorKind::InvalidValue, "below 16");
    assert_eq!(kind(p.open_frame_plan(-1.0, 1 << (usize::BITS - 1))), ErrorKind::InvalidValue, "past the address space");
    assert!(p.frame_plan().is_none(), "a refused open leaves nothing open");

    let len = p.open_frame_plan(-1.0, DEFAULT_OFFSET_ALIGNMENT).expect("open");
    let mut short = vec![7u8; len - 1];
    assert_eq!(p.eval_frame_into(&mut short).expect_err("short").kind, ErrorKind::InvalidValue);
    assert!(short.iter().all(|&b| b == 7), "a refused frame writes nothing");
    let mut arena = vec![0u8; len];
    let w = draw(&mut p, &mut arena);
    assert_eq!(written_record(&arena, &w[0]).frame_index, 0, "a refused frame doesn't count");
}
