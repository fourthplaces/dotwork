//! `dotwork.skin/v1`: strict reading and deterministic writing, the defaults (single-pass shorthand,
//! colour spaces, feedback resize), and `Skin::validate` over the document, the pass DAG and step
//! alignment.

mod common;

use dotwork_runtime::schema::skin::{
    Capability, ColorSpace, Expose, ExposeAs, FluidField, MixSpace, MotionSpec, OnResize, Skin, Stage, TextureFormat,
    Validation,
};
use dotwork_runtime::schema::{Curve, RuntimeClass};
use serde_json::{json, Value};

fn skin_of(value: Value) -> Skin {
    Skin::from_value(value).unwrap_or_else(|error| panic!("{error}"))
}

fn problems_of(value: Value) -> Vec<String> {
    skin_of(value).validate().problems
}

#[track_caller]
fn assert_says(lines: &[String], text: &str) {
    assert!(lines.iter().any(|line| line.contains(text)), "nothing says {text:?}:\n{lines:#?}");
}

#[track_caller]
fn assert_round_trip(skin: &Skin) {
    let text = skin.to_json();
    assert!(text.ends_with("}\n"));
    assert_eq!(text, skin.to_json(), "writing isn't deterministic");
    assert_eq!(&Skin::from_json(&text).unwrap_or_else(|error| panic!("{error}\n{text}")), skin);
}

/// One live wgsl pass and nothing else: the single-pass shorthand.
fn minimal() -> Value {
    json!({
        "format": "dotwork.skin",
        "version": 1,
        "id": "dots",
        "name": "Dots",
        "params": [{ "id": "size", "type": "number", "min": 0, "max": 1, "step": 0.1, "default": 0.5 }],
        "passes": [{ "id": "main", "kind": "wgsl", "entry": "shader.wgsl" }]
    })
}

/// Section 4.1's pipeline with section 4.3's sub-skin pass.
fn riso() -> Value {
    json!({
        "format": "dotwork.skin",
        "version": 1,
        "id": "doodle-riso",
        "name": "Doodle Riso",
        "runtimeClass": "brushwork",
        "capabilities": ["brushwork-gpu"],
        "slots": [
            { "id": "doodle", "kind": "image", "required": true },
            { "id": "headline", "kind": "text", "default": "CURRENTS", "maxChars": 48, "live": true }
        ],
        "params": [
            { "id": "ink", "type": "color", "role": "ink", "default": "#1d3fbb" },
            { "id": "paper", "type": "color", "role": "paper", "default": "#f4efe4" },
            { "id": "density", "type": "number", "min": 0, "max": 1, "step": 0.05, "default": 0.5, "cost": "bake" }
        ],
        "passes": [
            { "id": "cutout", "stage": "prepare", "kind": "ml", "op": "foreground-cutout" },
            { "id": "paint-bake", "stage": "bake", "kind": "brushwork" },
            { "id": "paint", "kind": "brushwork", "output": { "format": "rgba16_float" } },
            { "id": "title", "kind": "overlay" },
            {
                "id": "finish",
                "stage": "live",
                "kind": "skin",
                "ref": "skins/riso-print",
                "slots": { "source": "paint.out", "overlay": "title.out" },
                "roles": { "ink": "$root.ink", "paper": "$root.paper" },
                "expose": { "grain": "finish.grain", "misregister": { "as": "printShift", "sweet": [0, 2.5] } },
                "pin": { "halftoneMode": "round" }
            }
        ],
        "edges": [
            { "from": "doodle", "to": "cutout.source" },
            { "from": "doodle", "to": "paint-bake.source" },
            { "from": "cutout.out", "to": "paint-bake.mask" },
            { "from": "paint-bake.out", "to": "paint.dots" },
            { "from": "headline", "to": "title.text" }
        ],
        "output": "finish.out"
    })
}

/// A feedback pass feeding a second wgsl pass.
fn trails() -> Value {
    json!({
        "format": "dotwork.skin",
        "version": 1,
        "id": "trails",
        "name": "Trails",
        "capabilities": ["wgsl"],
        "mixSpace": "srgb",
        "passes": [
            {
                "id": "sim",
                "kind": "wgsl",
                "entry": "sim.wgsl",
                "feedback": true,
                "onResize": "resample",
                "warmupFrames": 120,
                "output": { "id": "state", "format": "rgba16_float", "scale": 0.5 }
            },
            { "id": "show", "kind": "wgsl", "entry": "show.wgsl", "colorSpace": "linear" }
        ],
        "edges": [{ "from": "sim.state", "to": "show.field" }],
        "output": "show.out"
    })
}

#[test]
fn the_currents_skin_reads_checks_and_writes_back_whole() {
    let folder = common::modules_dir().join("currents-wgsl");
    let skin = common::load_skin(&folder).unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(skin.params.len(), 31);
    assert_eq!(skin.output_port(), Some(("main", "out")));
    assert_eq!(skin.effective_runtime_class(), RuntimeClass::SandboxedGpu);
    assert_eq!(skin.effective_mix_space(), MixSpace::Oklab);
    assert_eq!(skin.needed_capabilities(), vec![Capability::Wgsl]);
    assert_eq!(skin.pass("main").map(|pass| pass.effective_color_space()), Some(ColorSpace::Srgb));
    assert_eq!(
        skin.transitions[0].motion,
        Some(MotionSpec::Spring { duration: 2.4, bounce: Some(0.0), delay: None })
    );

    let check = skin.validate();
    assert!(check.is_ok(), "{:#?}", check.problems);
    assert_eq!(check.warnings.len(), 3, "{:#?}", check.warnings);
    assert_eq!(
        check.warnings[0],
        "Param \"ballY\": default 0.672 isn't on its step (0.005 from 0.1); the nearest step is 0.67."
    );
    assert!(check.warnings[1].starts_with("Param \"stream\": default 0.0125 isn't on its step (0.001 from 0);"));
    assert!(check.warnings[2].starts_with("Param \"dusk\": default 0.85 isn't on its step (0.02 from 0);"));

    // Nothing is lost but the empty slots list, which a skin leaves out.
    let mut original = common::read_value(&folder.join("skin.json"));
    assert_eq!(original.as_object_mut().and_then(|object| object.remove("slots")), Some(json!([])));
    common::assert_same_json(&skin.to_value(), &original);
    assert_round_trip(&skin);
}

#[test]
fn a_single_pass_needs_no_output_and_defaults_stay_unwritten() {
    let skin = skin_of(minimal());
    assert_eq!(skin.output_port(), Some(("main", "out")));
    let pass = &skin.passes[0];
    assert_eq!(pass.effective_stage(), Stage::Live);
    assert_eq!(pass.output_format(), TextureFormat::Rgba8Unorm);
    assert_eq!(pass.output_scale(), 1.0);
    assert_eq!(pass.effective_color_space(), ColorSpace::Srgb);
    assert_eq!(skin.validate(), Validation::default());
    let text = skin.to_json();
    for key in ["\"stage\"", "\"output\"", "\"slots\"", "\"extra\"", "\"mixSpace\""] {
        assert!(!text.contains(key), "{key} written:\n{text}");
    }
    assert_round_trip(&skin);

    let mut two = minimal();
    two["passes"].as_array_mut().unwrap().push(json!({ "id": "glow", "kind": "wgsl", "entry": "glow.wgsl" }));
    assert_eq!(skin_of(two.clone()).output_port(), None);
    assert_says(&problems_of(two.clone()), "The skin has 2 passes and no output; name the one it shows");
    two["output"] = json!("main.color");
    assert_says(&problems_of(two), "The skin's output is \"main.color\", but pass \"main\"'s output is \"out\".");

    let mut none = minimal();
    none.as_object_mut().unwrap().remove("passes");
    assert_eq!(problems_of(none), vec!["The skin has no passes, so nothing draws it.".to_string()]);
}

#[test]
fn reading_is_strict() {
    fn refused(edit: impl FnOnce(&mut Value)) -> String {
        let mut value = minimal();
        edit(&mut value);
        Skin::from_value(value).unwrap_err().to_string()
    }
    assert!(refused(|value| value["colour"] = json!("red")).contains("colour"));
    assert!(refused(|value| value["passes"][0]["shader"] = json!("x.wgsl")).contains("shader"));
    assert!(refused(|value| value["format"] = json!("dotwork.look")).contains("\"dotwork.skin\""));
    assert!(refused(|value| {
        value.as_object_mut().unwrap().remove("format");
    })
    .contains("doesn't say a format"));
    assert_eq!(
        refused(|value| value["version"] = json!(2)),
        "This skin was written by a newer Dotwork (skin version 2). This build reads version 1."
    );
    assert!(refused(|value| value["version"] = json!("1")).contains("\"version\": 1"));
    assert!(refused(|value| {
        value["params"][0].as_object_mut().unwrap().remove("default");
    })
    .contains("missing \"default\""));

    let motion = |motion: Value| {
        refused(move |value| {
            value["defaultTransitions"] = json!({ "change": motion });
        })
    };
    assert!(motion(json!({ "kind": "cut", "duration": 1 })).contains("a cut motion has no \"duration\""));
    assert!(motion(json!({ "kind": "spring", "bounce": 0.2 })).contains("a spring motion needs \"duration\""));
    assert!(motion(json!({ "kind": "fluid" })).contains("a fluid motion needs \"field\""));
    assert!(motion(json!({ "kind": "wobble" })).contains("motion kind \"wobble\""));
    assert!(motion(json!({ "kind": "curve", "ease": "linear" })).contains("ease"));
}

#[test]
fn every_motion_kind_reads_writes_and_checks() {
    let mut value = minimal();
    value["defaultTransitions"] = json!({
        "enter": { "kind": "fluid", "field": "gather", "duration": 1.2 },
        "change": { "kind": "curve", "curve": "spring(0.3)", "duration": 0.8, "delay": 0.1 },
        "exit": { "kind": "path", "pathId": "swoop", "spread": 0.2, "stagger": 0.05 }
    });
    value["scenes"] = json!([
        { "id": "a", "transition": { "change": { "kind": "cut" } } },
        {
            "id": "b",
            "params": { "size": 0.3 },
            "transition": {
                "enter": { "kind": "inherit" },
                "exit": { "kind": "spring", "duration": 0.6, "bounce": 0.2, "delay": 0.25 }
            }
        }
    ]);
    let skin = skin_of(value.clone());
    let defaults = skin.default_transitions.clone().unwrap();
    assert_eq!(defaults.enter, Some(MotionSpec::Fluid { field: FluidField::Gather, duration: Some(1.2), delay: None }));
    let change = defaults.change.unwrap();
    assert!(change.is_legacy_curve_spring());
    assert_eq!(change.curve(), Some(Curve::Spring { bounce: 0.3 }));
    assert_eq!(change.delay(), 0.1);
    assert_eq!(
        defaults.exit,
        Some(MotionSpec::Path {
            path_id: "swoop".to_string(),
            spread: Some(0.2),
            stagger: Some(0.05),
            duration: None,
            delay: None
        })
    );
    let cut = skin.scene("a").and_then(|scene| scene.transition.clone()).and_then(|slots| slots.change).unwrap();
    assert_eq!(cut, MotionSpec::Cut { delay: None });
    assert_eq!(cut.delay(), 0.0);
    assert_eq!(skin.scene("b").and_then(|scene| scene.transition.clone()).and_then(|slots| slots.enter), Some(MotionSpec::Inherit));
    assert_eq!(skin.validate(), Validation::default());
    let text = skin.to_json();
    assert!(text.contains("\"pathId\": \"swoop\""), "{text}");
    assert_round_trip(&skin);

    let mut wrong = value;
    wrong["scenes"][1]["transition"]["exit"]["bounce"] = json!(0.97);
    wrong["scenes"][0]["transition"]["change"]["delay"] = json!(-1);
    wrong["defaultTransitions"]["change"]["curve"] = json!("wobble");
    wrong["defaultTransitions"]["enter"]["field"] = json!("gusty");
    let problems = problems_of(wrong);
    assert_says(&problems, "Scene \"b\" (exit): its bounce 0.97 is outside (-1, 0.95].");
    assert_says(&problems, "Scene \"a\" (change): its delay is negative.");
    assert_says(&problems, "defaultTransitions (change): curve \"wobble\" isn't one this build knows.");
    assert_says(&problems, "defaultTransitions (enter): fluid field \"gusty\" isn't one this build knows");
    assert_eq!(problems.len(), 4, "{problems:#?}");
}

#[test]
fn a_sub_skin_pipeline_resolves_defaults_and_bindings() {
    let skin = skin_of(riso());
    assert_eq!(skin.validate(), Validation::default());
    assert_eq!(skin.output_port(), Some(("finish", "out")));
    assert_eq!(skin.effective_runtime_class(), RuntimeClass::Brushwork);
    assert_eq!(skin.needed_capabilities(), Vec::<Capability>::new());
    assert_eq!(skin.pass("paint").map(|pass| pass.effective_color_space()), Some(ColorSpace::Linear));
    assert_eq!(skin.pass("title").map(|pass| pass.effective_color_space()), Some(ColorSpace::Srgb));
    let finish = skin.pass("finish").unwrap();
    assert_eq!(finish.reference.as_deref(), Some("skins/riso-print"));
    assert_eq!(finish.expose["grain"].id(), "finish.grain");
    assert_eq!(
        finish.expose["misregister"],
        Expose::As(ExposeAs { name: "printShift".to_string(), sweet: Some(vec![json!(0), json!(2.5)]) })
    );
    assert_round_trip(&skin);

    fn problems_with(edit: &dyn Fn(&mut Value)) -> Vec<String> {
        let mut value = riso();
        edit(&mut value);
        problems_of(value)
    }
    fn edge(from: &str, to: &str) -> impl Fn(&mut Value) {
        let edge = json!({ "from": from, "to": to });
        move |value: &mut Value| value["edges"].as_array_mut().unwrap().push(edge.clone())
    }
    assert_says(
        &problems_with(&edge("finish.out", "paint.prev")),
        "The skin's passes form a loop through \"finish\", \"paint\";",
    );
    assert_says(
        &problems_with(&edge("title.out", "paint-bake.title")),
        "Pass \"paint-bake\" (bake) reads pass \"title\" (live), which runs at a later stage.",
    );
    assert_says(
        &problems_with(&edge("headline", "finish.source")),
        "Pass \"finish\"'s input \"source\" is fed 2 times; an input has one source.",
    );
    assert_says(&problems_with(&edge("glyphs", "title.text")), "comes from \"glyphs\", which is neither a slot nor");
    assert_says(&problems_with(&edge("paint.out", "glaze.source")), "goes to pass \"glaze\", which isn't in the skin.");
    assert_says(
        &problems_with(&|value| value["passes"][0]["stage"] = json!("live")),
        "Pass \"cutout\": a ml pass doesn't run at the live stage.",
    );
    assert_says(
        &problems_with(&|value| value["passes"][4]["roles"]["ink"] = json!("$root.chrome")),
        "binds role \"ink\" to \"$root.chrome\", but no param of the skin has role \"chrome\".",
    );
    assert_says(
        &problems_with(&|value| value["passes"][4]["roles"]["ink"] = json!("ink")),
        "a role binds to \"$root.<role>\"",
    );
    assert_says(
        &problems_with(&|value| value["passes"][4]["slots"]["source"] = json!("paint.color")),
        "fills its slot \"source\" from \"paint.color\", but pass \"paint\"'s output is \"out\"",
    );
    assert_says(
        &problems_with(&|value| value["passes"][4]["expose"]["misregister"]["as"] = json!("density")),
        "exposes \"misregister\" as \"density\", which is already a param of the skin.",
    );
    assert_says(
        &problems_with(&|value| value["passes"][4]["pin"]["grain"] = json!(0.4)),
        "Pass \"finish\" both pins and exposes \"grain\".",
    );
    assert_says(
        &problems_with(&|value| {
            value["passes"][4].as_object_mut().unwrap().remove("ref");
        }),
        "Pass \"finish\" is a skin pass with no ref.",
    );
    assert_says(
        &problems_with(&|value| value["passes"][3]["pin"] = json!({ "size": 2 })),
        "Pass \"title\" sets ref, slots, roles, expose or pin, which only a skin pass does.",
    );
    assert_says(
        &problems_with(&|value| value["capabilities"] = json!(["wgsl"])),
        "Pass \"paint-bake\" needs brushwork-gpu or brushwork-js, which the skin's capabilities don't list.",
    );
    assert_says(
        &problems_with(&|value| {
            value["passes"][0].as_object_mut().unwrap().remove("op");
        }),
        "Pass \"cutout\" is an ml pass with no op.",
    );
}

#[test]
fn feedback_formats_and_capabilities() {
    let skin = skin_of(trails());
    assert_eq!(skin.validate(), Validation::default());
    assert_eq!(skin.effective_mix_space(), MixSpace::Srgb);
    assert_eq!(skin.effective_runtime_class(), RuntimeClass::SandboxedGpu);
    let sim = skin.pass("sim").unwrap();
    assert!(sim.has_feedback());
    assert_eq!(sim.effective_on_resize(), OnResize::Resample);
    assert_eq!(sim.warmup_frames, Some(120));
    assert_eq!(sim.output_id(), "state");
    assert_eq!(sim.output_scale(), 0.5);
    assert_eq!(sim.effective_color_space(), ColorSpace::Linear);
    let show = skin.pass("show").unwrap();
    assert_eq!(show.output_format(), TextureFormat::Rgba8Unorm);
    assert_eq!(show.effective_color_space(), ColorSpace::Linear);
    assert_eq!(show.effective_on_resize(), OnResize::Clear);
    assert_round_trip(&skin);

    fn check_with(edit: &dyn Fn(&mut Value)) -> Validation {
        let mut value = trails();
        edit(&mut value);
        skin_of(value).validate()
    }
    assert_says(
        &check_with(&|value| value["passes"][0]["stage"] = json!("bake")).problems,
        "Pass \"sim\" asks for feedback, which only a live wgsl or metal pass has",
    );
    assert!(check_with(&|value| value["passes"][0]["kind"] = json!("metal")).is_ok());
    assert_says(
        &check_with(&|value| value["passes"][0]["kind"] = json!("overlay")).problems,
        "Pass \"sim\" asks for feedback",
    );
    let resize = check_with(&|value| value["passes"][1]["onResize"] = json!("resample"));
    assert_says(
        &resize.problems,
        "Pass \"show\" sets onResize or warmupFrames without feedback; only a feedback pass has them.",
    );
    assert!(resize.warnings.is_empty(), "{:#?}", resize.warnings);
    assert_says(
        &check_with(&|value| value["passes"][0]["output"]["scale"] = json!(0.3)).problems,
        "Pass \"sim\"'s output scale 0.3 isn't 1, 0.5 or 0.25.",
    );
    assert_says(
        &check_with(&|value| value["passes"][0]["output"]["format"] = json!("rgba32_float")).problems,
        "Pass \"sim\"'s output format \"rgba32_float\" isn't one this build knows; use rgba8_unorm, rgba16_float.",
    );
    assert_says(
        &check_with(&|value| value["edges"][0]["from"] = json!("sim.out")).problems,
        "comes from \"sim.out\", but pass \"sim\"'s output is \"state\"",
    );
    let unlisted = check_with(&|value| value["capabilities"] = json!(["brushwork-js"])).problems;
    assert_says(&unlisted, "Pass \"sim\" needs wgsl, which the skin's capabilities don't list.");
    assert_says(&unlisted, "Pass \"show\" needs wgsl");

    let page = json!({ "id": "page", "kind": "web-frame", "entry": "index.html" });
    let mut framed = trails();
    framed["passes"].as_array_mut().unwrap().push(page);
    assert_eq!(skin_of(framed.clone()).effective_runtime_class(), RuntimeClass::WebFrame);
    assert_eq!(skin_of(framed.clone()).needed_capabilities(), vec![Capability::Wgsl, Capability::WebFrame]);
    framed["runtimeClass"] = json!("sandboxed-gpu");
    let problems = problems_of(framed);
    assert_says(&problems, "Pass \"page\" runs a web page, which only a web-frame skin may (this one is sandboxed-gpu).");
    assert_says(&problems, "Pass \"page\" needs web-frame, which the skin's capabilities don't list.");
}

#[test]
fn the_document_is_checked_part_by_part() {
    let value = json!({
        "format": "dotwork.skin",
        "version": 1,
        "id": "doc",
        "name": "Doc",
        "temporal": "sometimes",
        "slots": [
            { "id": "photo", "kind": "image", "maxChars": 10 },
            { "id": "scroll", "kind": "text", "default": 5 }
        ],
        "params": [
            { "id": "size", "type": "number", "min": 2, "max": 1, "default": 1.5 },
            { "id": "size", "type": "number", "default": 0 },
            { "id": "mode", "type": "choice", "default": "a" },
            { "id": "tint", "type": "color", "default": "teal", "sweet": ["#ffffff", 3] },
            { "id": "on", "type": "bool", "default": 1, "sweet": [true] },
            { "id": "far", "type": "number", "min": 0, "max": 1, "default": 3, "sweet": [0.8, 0.2], "cost": "later" },
            { "id": "spin", "type": "number", "min": 0, "max": 360, "wrap": 360, "default": 400 }
        ],
        "signals": [
            { "id": "tap", "kind": "cue", "type": "number" },
            { "id": "mood", "kind": "driver", "type": "choice" },
            { "id": "scroll", "kind": "driver", "min": 0, "max": 1 }
        ],
        "layers": [
            {
                "id": "water",
                "owns": ["far", "ghost"],
                "initial": "frozen",
                "blend": { "input": "tap", "stops": [{ "at": 0, "state": "calm" }] }
            },
            {
                "id": "sky",
                "owns": ["far"],
                "blend": { "input": "pointer.x", "stops": [{ "at": 0, "state": "dawn" }, { "at": 1, "state": "calm" }] }
            }
        ],
        "states": [
            { "id": "calm", "layer": "water", "values": { "far": 0.5, "spin": 10 } },
            { "id": "calm", "layer": "water" },
            { "id": "dawn", "layer": "sky", "values": { "far": "high" } }
        ],
        "transitions": [
            { "from": "*", "to": "calm", "layer": "water", "when": "scroll > 0.5" },
            { "from": "calm", "to": "storm", "layer": "water", "when": "shake" },
            { "from": "calm", "to": "calm", "layer": "moon", "when": "a b" }
        ],
        "scenes": [
            {
                "id": "night",
                "params": { "far": 0.2, "nope": 1, "mode": "z" },
                "states": { "water": "calm", "lake": "calm", "sky": "calm" }
            }
        ],
        "passes": [{ "id": "main", "kind": "wgsl", "entry": "shader.wgsl" }]
    });
    let skin = skin_of(value);
    assert_round_trip(&skin);
    let check = skin.validate();
    let problems = &check.problems;
    for expected in [
        "Temporal \"sometimes\" isn't one this build knows; use on-demand, continuous.",
        "Param id \"size\" is used 2 times; ids must be unique.",
        "Signal or slot id \"scroll\" is used 2 times; ids must be unique.",
        "Param \"size\": min 2 is above max 1.",
        "Param \"mode\" is a choice with no options.",
        "Param \"mode\"'s default \"a\" doesn't suit a choice param.",
        "Param \"tint\"'s default \"teal\" doesn't suit a color param.",
        "Param \"tint\"'s sweet spot [\"#ffffff\",3] isn't a list of colours.",
        "Param \"on\"'s default 1 doesn't suit a bool param.",
        "Param \"on\" is a bool param, which has no sweet spot.",
        "Param \"far\"'s cost \"later\" isn't one this build knows",
        "Param \"far\"'s default 3 is outside 0 to 1.",
        "Param \"far\"'s sweet spot [0.8,0.2] isn't [low, high].",
        "Signal \"tap\" is a cue, a pulse with no value",
        "Signal \"mood\" is a choice driver with no options.",
        "Slot \"photo\" has maxChars, but only a text slot does.",
        "Slot \"scroll\"'s default 5 isn't text.",
        "Layer \"water\" owns \"ghost\", which isn't a param.",
        "Param \"far\" is owned by layers \"water\" and \"sky\"; a param belongs to one layer.",
        "Layer \"water\" starts in \"frozen\", which isn't one of its states.",
        "Layer \"water\" blends by \"tap\", which isn't a driver signal.",
        "Layer \"sky\"'s blend stop at 1 is \"calm\", which isn't one of its states.",
        "State \"calm\" sets \"spin\", which its layer \"water\" doesn't own.",
        "State \"calm\" is declared 2 times on layer \"water\"",
        "State \"dawn\"'s value for \"far\": \"high\" doesn't suit a number param.",
        "goes to \"storm\", which isn't a state of layer \"water\".",
        "waits for \"shake\", which isn't a signal.",
        "is on layer \"moon\", which isn't a layer.",
        "its condition \"a b\" doesn't read.",
        "Scene \"night\" sets \"nope\", which isn't a param.",
        "Scene \"night\"'s value for \"mode\": \"z\" doesn't suit a choice param.",
        "Scene \"night\" puts layer \"lake\", which isn't a layer, in \"calm\".",
        "Scene \"night\" puts layer \"sky\" in \"calm\", which isn't one of its states.",
    ] {
        assert_says(problems, expected);
    }
    // A wrapping param's default may sit past max, an ambient driver can blend, a wildcard `from` and
    // a comparison on a declared driver read.
    for clean in ["\"spin\"'s default", "blends by \"pointer.x\"", "\"*\" →", "\"scroll\", which isn't a signal"] {
        assert!(!problems.iter().any(|problem| problem.contains(clean)), "{clean}: {problems:#?}");
    }

    let mut header = minimal();
    header["name"] = json!(" ");
    header["passes"][0]["id"] = json!("main.pass");
    let problems = problems_of(header);
    assert_says(&problems, "The skin has no name.");
    assert_says(&problems, "Pass \"main.pass\": a pass id is a word without dots");
}

#[test]
fn step_warnings_cover_defaults_and_sweet_bounds() {
    let mut value = minimal();
    value["params"] = json!([
        { "id": "flow", "type": "number", "min": -90, "max": 90, "step": 1, "default": 31, "sweet": [15, 40] },
        { "id": "duty", "type": "number", "min": 0.2, "max": 0.9, "step": 0.01, "default": 0.56, "sweet": [0.5, 0.65] },
        { "id": "grain", "type": "number", "min": 0, "max": 1, "step": 0.05, "default": 0.5, "sweet": [0.123, 0.5] },
        { "id": "free", "type": "number", "min": 0, "max": 1, "default": 0.333, "sweet": [0.1, 0.77] }
    ]);
    let check = skin_of(value).validate();
    assert!(check.is_ok(), "{:#?}", check.problems);
    assert_eq!(
        check.warnings,
        vec!["Param \"grain\": sweet bound 0.123 isn't on its step (0.05 from 0); the nearest step is 0.1.".to_string()]
    );
}
