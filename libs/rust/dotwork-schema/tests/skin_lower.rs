//! A canonical skin lowered to the `.dotwork` package skin (`bundle_skin_from_json`, `Skin::lower`),
//! `skin_warnings_json`, and the edge decoders (`decode_skin`) over every example look, every module,
//! every example board and a brushwork book.

mod common;

use dotwork_schema::skin::{self, decode_skin, MixSpace, PassKind, RECIPE_KEY};
use dotwork_schema::{
    bundle_skin_from_json, bundle_skin_from_json_with, skin_warnings_json, upgrade_legacy_module, Backend, Baked, Board,
    CostTier, DotworkBundle, ModuleManifest, ParamCost, ParamTarget, PressKind, RuntimeClass, SchemaError, Skin,
    SkinConfig, SlotKind, Temporal, DOTWORK_FORMAT, DOTWORK_VERSION, SHADERS_RUNNER,
};
use serde_json::{json, Map, Value};

fn currents_raw() -> String {
    common::read(&common::modules_dir().join("currents-wgsl").join("skin.json"))
}

#[track_caller]
fn lowered(raw: &str) -> Skin {
    bundle_skin_from_json(raw).unwrap_or_else(|error| panic!("{error}"))
}

/// What `DotworkBundle::problems` says of an unbaked bundle around the package skin.
fn closure_problems(skin: Skin, runtime_class: RuntimeClass) -> Vec<String> {
    let bundle = DotworkBundle {
        format: DOTWORK_FORMAT.to_string(),
        version: DOTWORK_VERSION,
        runtime_class,
        skin_hash: "unhashed".to_string(),
        skin,
        config: SkinConfig::default(),
        baked: Baked::default(),
        receipt: None,
        unknown: Map::new(),
    };
    bundle.problems()
}

/// A feedback pass feeding a second wgsl pass (as in tests/skin.rs).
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

/// An ml prepare pass, a brushwork bake, a live brushwork pass, an overlay and a sub-skin (as in
/// tests/skin.rs).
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

const BOOK: &str = r##"{
  "name": "The Gull",
  "palette": { "sea": "#1d3fbb" },
  "entities": {
    "sky": { "name": "Sky", "dots": 1200 },
    "gull": { "name": "Gull", "transition": { "change": { "kind": "River", "values": { "speed": 0.4 } } } },
    "boat": { "name": "Boat" }
  },
  "scenes": [
    { "name": "Dawn", "holds": { "sky": { "at": [0.5, 0.2] }, "gull": { "at": [0.3, 0.4], "size": 0.2 } } },
    { "name": "Night", "holds": { "boat": { "at": [0.6, 0.3] } } }
  ],
  "cover": "kept"
}"##;

#[test]
fn the_currents_skin_lowers_to_a_closed_package() {
    let raw = currents_raw();
    let package = lowered(&raw);
    let document = &package.document;
    assert_eq!(document.schema, "render-document/v2");
    assert_eq!(document.id, "doc-currents");
    assert_eq!(document.nodes.len(), 1);
    let node = &document.nodes[0];
    assert_eq!((node.id.as_str(), node.module.as_str()), ("main", "currents"));
    assert_eq!(node.preset.as_deref(), Some("currents-classic"));
    assert!(document.edges.is_empty());
    assert_eq!((document.output.node.as_str(), document.output.port.as_str()), ("main", "out"));

    assert_eq!(package.modules.keys().collect::<Vec<_>>(), ["currents"]);
    let module = &package.modules["currents"];
    assert_eq!(module.name, "Currents (Tame Impala)");
    assert_eq!(module.temporal, Temporal::Continuous);
    assert_eq!(module.targets.len(), 1);
    assert_eq!(module.targets[0].backend, Backend::Wgsl);
    assert_eq!(module.targets[0].entry.as_deref(), Some("shaders/currents.wgsl"));
    assert_eq!(module.targets[0].libs, Some(vec!["lt::hash".to_string(), "lt::noise".to_string()]));
    assert_eq!(module.params.len(), 31);
    let tilt = module.param("tilt").unwrap();
    assert_eq!(tilt.press.as_ref().map(|press| (press.min, press.max)), Some((Some(40.0), Some(55.0))));
    assert_eq!(tilt.cost, Some(ParamCost::Tier(CostTier::Live)));
    let chrome = module.param("chrome").unwrap();
    assert_eq!(chrome.role.as_deref(), Some("chrome"));
    assert_eq!(chrome.press.as_ref().map(|press| &press.policy), Some(&PressKind::SweetPalette));
    let seed = module.param("seed").unwrap();
    assert_eq!(seed.press.as_ref().map(|press| &press.policy), Some(&PressKind::Rollable));
    assert_eq!(module.param("stir").and_then(|stir| stir.hidden), Some(true));
    let inputs = module.inputs.as_deref().unwrap_or_default();
    assert_eq!(inputs.len(), 1);
    assert_eq!(
        (inputs[0].id.as_str(), inputs[0].kind.as_deref(), inputs[0].port.as_deref()),
        ("tap", Some("trigger"), Some("signal"))
    );
    assert_eq!(module.presets.keys().collect::<Vec<_>>(), ["currents-classic", "cyan-wake", "amber-dusk"]);
    assert_eq!(module.states.as_deref().unwrap_or_default().len(), 2);
    let transitions = module.transitions.as_deref().unwrap_or_default();
    assert_eq!(transitions.len(), 2);
    assert_eq!(transitions[0].curve.as_deref(), Some("spring(0)"));
    assert_eq!(transitions[0].duration, Some(2.4));
    assert_eq!(transitions[0].when.as_deref(), Some("tap"));
    assert_eq!(transitions[0].unknown.get("motion"), Some(&json!({ "kind": "spring", "duration": 2.4, "bounce": 0.0 })));
    let layers = module.layers.as_deref().unwrap_or_default();
    assert_eq!(layers[0].dials, Some(vec!["stir".to_string()]));
    assert_eq!(module.extra.as_ref().and_then(|extra| extra.get("sizes")), Some(&json!(["1:1", "4:5", "9:16"])));

    let interface = &document.interface;
    assert_eq!(interface.params.len(), 30, "every param but the hidden stir");
    assert!(interface.params.iter().all(|param| param.target.node == "main" && param.target.param == param.id));
    let roles: Vec<&str> = interface.roles.iter().map(|role| role.role.as_str()).collect();
    assert_eq!(roles, ["chrome", "accent", "ink", "paper"]);
    assert_eq!(interface.cues.iter().map(|cue| cue.id.as_str()).collect::<Vec<_>>(), ["tap"]);
    assert_eq!(document.cues[0].action.action, "trigger_input");
    assert_eq!(document.cues[0].action.node.as_deref(), Some("main"));
    assert_eq!(document.cues[0].action.input.as_deref(), Some("tap"));

    let scenes: Vec<&str> = document.scenes.iter().map(|scene| scene.id.as_str()).collect();
    assert_eq!(scenes, ["currents-classic", "cyan-wake", "amber-dusk", "state-water-calm", "state-water-stirred"]);
    assert_eq!(document.scenes[1].body.kind, "overrides");
    assert_eq!(document.scenes[1].body.params["main"]["ink"], json!("#a3d5ea"));
    assert_eq!(
        document.scenes[3].body.states.as_ref().map(|states| states["main"]["water"].as_str()),
        Some("calm")
    );

    assert_eq!(package.stages.len(), 1);
    assert_eq!(package.stages[0].id, "shaders");
    assert_eq!(package.stages[0].tier, CostTier::Rebake);
    assert_eq!(package.stages[0].run.as_deref(), Some(SHADERS_RUNNER));
    assert!(package.slots.is_empty());

    // The recipe is the whole canonical skin, and reads back as it.
    let canonical = skin::Skin::from_json(&raw).unwrap();
    assert_eq!(package.unknown.get(RECIPE_KEY), Some(&canonical.to_value()));
    assert_eq!(skin::Skin::from_value(package.unknown[RECIPE_KEY].clone()).unwrap(), canonical);
    assert_eq!(package, canonical.lower().unwrap());

    let text = serde_json::to_string(&package).unwrap();
    assert_eq!(serde_json::from_str::<Skin>(&text).unwrap(), package);

    let problems = closure_problems(package, RuntimeClass::SandboxedGpu);
    assert!(problems.is_empty(), "{problems:#?}");
}

#[test]
fn warnings_come_back_and_problems_refuse() {
    let warnings = skin_warnings_json(&currents_raw()).unwrap();
    assert_eq!(warnings.len(), 3, "{warnings:#?}");
    assert!(warnings.iter().all(|warning| warning.contains("isn't on its step")), "{warnings:#?}");

    let mut broken: Value = serde_json::from_str(&currents_raw()).unwrap();
    broken["output"] = json!("paint.out");
    let raw = broken.to_string();
    for error in [bundle_skin_from_json(&raw).unwrap_err(), skin_warnings_json(&raw).unwrap_err()] {
        match error {
            SchemaError::Invalid(message) => {
                assert!(message.contains("The skin's output is pass \"paint\", which isn't in the skin."), "{message}")
            }
            other => panic!("{other}"),
        }
    }

    // An authored skin is read strictly: a key it doesn't declare is refused, not dropped.
    let mut unknown: Value = serde_json::from_str(&currents_raw()).unwrap();
    unknown["colour"] = json!("red");
    assert!(bundle_skin_from_json(&unknown.to_string()).is_err());

    let error = decode_skin(r#"{ "format": "dotwork.bundle", "version": 1 }"#).unwrap_err().to_string();
    assert!(error.contains("A \"dotwork.bundle\" file isn't a skin, look, render module, board or book."), "{error}");
}

#[test]
fn a_multi_pass_skin_lowers_to_a_node_and_module_per_pass() {
    let package = lowered(&trails().to_string());
    let document = &package.document;
    let nodes: Vec<(&str, &str)> = document.nodes.iter().map(|node| (node.id.as_str(), node.module.as_str())).collect();
    assert_eq!(nodes, [("sim", "sim"), ("show", "show")]);
    assert_eq!(document.edges.len(), 1);
    let edge = &document.edges[0];
    assert_eq!(
        (edge.from.node.as_str(), edge.from.port.as_str(), edge.to.node.as_str(), edge.to.port.as_str()),
        ("sim", "state", "show", "field")
    );
    assert_eq!((document.output.node.as_str(), document.output.port.as_str()), ("show", "out"));

    let sim = &package.modules["sim"];
    assert_eq!(sim.name, "Trails (sim)");
    assert!(sim.inputs.is_none());
    let target = &sim.targets[0];
    assert_eq!(target.unknown.get("feedback"), Some(&json!(true)));
    assert_eq!(target.unknown.get("onResize"), Some(&json!("resample")));
    assert_eq!(target.unknown.get("warmupFrames"), Some(&json!(120)));
    assert_eq!(target.unknown.get("scale"), Some(&json!(0.5)));
    let outputs = sim.outputs.as_deref().unwrap_or_default();
    assert_eq!((outputs[0].id.as_str(), outputs[0].format.as_deref()), ("state", Some("rgba16_float")));
    assert_eq!(sim.extra.as_ref().and_then(|extra| extra.get("mixSpace")), Some(&json!("srgb")));

    let show = &package.modules["show"];
    let inputs = show.inputs.as_deref().unwrap_or_default();
    assert_eq!(inputs.len(), 1);
    assert_eq!((inputs[0].id.as_str(), inputs[0].port.as_deref()), ("field", Some("surface")));
    assert_eq!(show.targets[0].unknown.get("colorSpace"), Some(&json!("linear")));

    assert_eq!(package.stages.iter().map(|stage| stage.id.as_str()).collect::<Vec<_>>(), ["shaders"]);
    let problems = closure_problems(package, RuntimeClass::SandboxedGpu);
    assert!(problems.is_empty(), "{problems:#?}");
}

#[test]
fn stages_slots_and_sub_skins_lower_with_what_they_depend_on() {
    let raw = riso().to_string();
    let package = lowered(&raw);
    let document = &package.document;
    let nodes: Vec<(&str, &str)> = document.nodes.iter().map(|node| (node.id.as_str(), node.module.as_str())).collect();
    assert_eq!(
        nodes,
        [("paint-bake", "paint-bake"), ("paint", "paint"), ("title", "title"), ("finish", "skins/riso-print")]
    );
    assert_eq!(
        document.node("finish").map(|node| Value::Object(node.params.clone())),
        Some(json!({ "halftoneMode": "round" }))
    );
    let edges: Vec<String> = document
        .edges
        .iter()
        .map(|edge| format!("{}.{} -> {}.{}", edge.from.node, edge.from.port, edge.to.node, edge.to.port))
        .collect();
    assert_eq!(edges, ["paint-bake.out -> paint.dots", "title.out -> finish.overlay", "paint.out -> finish.source"]);
    assert_eq!(document.output.node, "finish");
    assert_eq!(package.modules.keys().collect::<Vec<_>>(), ["paint", "paint-bake", "title"]);

    let paint_bake = &package.modules["paint-bake"];
    assert_eq!(paint_bake.targets[0].backend, Backend::Compute);
    assert_eq!(paint_bake.targets[0].capability.as_deref(), Some("brushwork-gpu"));
    let inputs = paint_bake.inputs.as_deref().unwrap_or_default();
    assert_eq!(inputs.iter().map(|input| input.id.as_str()).collect::<Vec<_>>(), ["source", "mask"]);
    assert_eq!(inputs[0].slot.as_ref().map(|slot| &slot.kind), Some(&SlotKind::Image));
    assert_eq!(inputs[1].port.as_deref(), Some("surface"));
    let title = &package.modules["title"];
    assert_eq!(title.targets[0].capability.as_deref(), Some("overlay"));
    let text = &title.inputs.as_deref().unwrap_or_default()[0];
    assert_eq!(text.id, "text");
    assert_eq!(text.slot.as_ref().and_then(|slot| slot.placeholder.as_deref()), Some("CURRENTS"));

    let slots: Vec<(&str, Option<(&str, &str)>)> = package
        .slots
        .iter()
        .map(|slot| (slot.id.as_str(), slot.target.as_ref().map(|target| (target.node.as_str(), target.port.as_str()))))
        .collect();
    assert_eq!(slots, [("doodle", Some(("paint-bake", "source"))), ("headline", Some(("title", "text")))]);
    assert_eq!(package.slots[0].kind, SlotKind::Image);
    assert_eq!(package.slots[0].cost_estimate.as_ref().map(|cost| &cost.tier), Some(&CostTier::Prepare));
    assert_eq!(package.slots[0].unknown.get("required"), Some(&json!(true)));
    assert_eq!(package.slots[1].fallback.as_deref(), Some("CURRENTS"));
    assert_eq!(package.slots[1].max_chars, Some(48));
    assert_eq!(package.slots[1].unknown.get("live"), Some(&json!(true)));

    assert_eq!(package.stages.iter().map(|stage| stage.id.as_str()).collect::<Vec<_>>(), ["cutout", "paint-bake"]);
    let cutout = &package.stages[0];
    assert_eq!(cutout.tier, CostTier::Prepare);
    assert_eq!(cutout.run.as_deref(), Some("foreground-cutout"));
    assert_eq!(cutout.node.as_deref(), Some("paint-bake"));
    assert!(cutout.after.is_empty());
    assert_eq!(cutout.slots, ["doodle"]);
    let bake = &package.stages[1];
    assert_eq!(bake.tier, CostTier::Rebake);
    assert_eq!(bake.node.as_deref(), Some("paint-bake"));
    assert_eq!(bake.after, ["cutout"]);
    assert_eq!(bake.slots, ["doodle"]);
    assert_eq!(bake.params, [ParamTarget::new("paint-bake", "density")]);

    let params: Vec<(&str, &str, &str)> = document
        .interface
        .params
        .iter()
        .map(|param| (param.id.as_str(), param.target.node.as_str(), param.target.param.as_str()))
        .collect();
    assert_eq!(
        params,
        [
            ("ink", "paint-bake", "ink"),
            ("paper", "paint-bake", "paper"),
            ("density", "paint-bake", "density"),
            ("finish.grain", "finish", "grain"),
            ("printShift", "finish", "misregister")
        ]
    );
    assert_eq!(document.interface.params[4].unknown.get("sweet"), Some(&json!([0, 2.5])));
    let ink = &document.interface.roles[0];
    assert_eq!(ink.role, "ink");
    assert_eq!(ink.targets.iter().map(|target| target.node.as_str()).collect::<Vec<_>>(), ["paint-bake", "paint", "title"]);

    // Without the sub-skin's module the package isn't closed, and says so.
    let problems = closure_problems(package, RuntimeClass::Brushwork);
    assert_eq!(problems, ["Node \"finish\" uses module \"skins/riso-print\", which the skin doesn't include."]);

    // A resolver brings it in: the node names it, and the outer roles reach its params.
    let raw_module = common::read(&common::modules_dir().join("riso-print").join("module.json"));
    let riso_print = upgrade_legacy_module(&raw_module).unwrap();
    let resolve = |reference: &str| (reference == "skins/riso-print").then(|| riso_print.clone());
    let package = bundle_skin_from_json_with(&raw, &resolve).unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(package.document.node("finish").map(|node| node.module.as_str()), Some("riso-print"));
    assert!(package.modules.contains_key("riso-print"));
    let ink = package.document.interface.roles.iter().find(|role| role.role == "ink").unwrap();
    assert!(ink.targets.contains(&ParamTarget::new("finish", "inkPrimary")), "{:#?}", ink.targets);
    assert!(ink.targets.contains(&ParamTarget::new("finish", "inkSecondary")), "{:#?}", ink.targets);
    assert_eq!(package.document.interface.params[3].label, None, "riso-print has no grain param to label it");
    assert_eq!(package.document.interface.params[4].label.as_deref(), Some("Plate Offset (px)"));
}

#[test]
fn every_module_reads_as_a_one_pass_skin_and_lowers_back() {
    let mut failures = Vec::new();
    for path in common::module_files() {
        let raw = common::read(&path);
        let name = path.parent().and_then(|folder| folder.file_name()).unwrap().to_string_lossy().into_owned();
        let module = upgrade_legacy_module(&raw).unwrap();
        if module.targets.iter().all(|target| target.backend == Backend::Plugin) {
            let error = bundle_skin_from_json(&raw).unwrap_err().to_string();
            assert!(error.contains("has no wgsl, metal or web target (it has plugin)"), "{name}: {error}");
            continue;
        }
        let skin = match decode_skin(&raw) {
            Ok(skin) => skin,
            Err(error) => {
                failures.push(format!("{name} reads: {error}"));
                continue;
            }
        };
        assert_eq!(skin.id, module.id, "{name}");
        assert_eq!(skin.mix_space, None, "{name}");
        assert_eq!(skin.passes.len(), 1, "{name}");
        assert_eq!(skin.passes[0].id, "main", "{name}");
        assert_eq!(skin.params.len(), module.params.len(), "{name}");
        assert_eq!(skin.scenes.len(), module.presets.len(), "{name}");
        let package = match bundle_skin_from_json(&raw) {
            Ok(package) => package,
            Err(error) => {
                failures.push(format!("{name} lowers: {error}"));
                continue;
            }
        };
        assert_eq!(package.document.nodes[0].id, "main", "{name}");
        assert_eq!(package.document.nodes[0].module, module.id, "{name}");
        let back = &package.modules[&module.id];
        assert_eq!(back.targets.len(), module.targets.len(), "{name}: every target is kept");
        assert_eq!(
            back.params.iter().map(|param| param.id.as_str()).collect::<Vec<_>>(),
            module.params.iter().map(|param| param.id.as_str()).collect::<Vec<_>>(),
            "{name}"
        );
        for (back, original) in back.params.iter().zip(&module.params) {
            assert_eq!(back.press, original.press, "{name}/{}: press", original.id);
            assert_eq!(back.cost, original.cost, "{name}/{}: cost", original.id);
            assert_eq!(back.default, original.default, "{name}/{}: default", original.id);
        }
        assert_eq!(back.presets.keys().collect::<Vec<_>>(), module.presets.keys().collect::<Vec<_>>(), "{name}");
        assert_eq!(package.unknown[RECIPE_KEY], skin.to_value(), "{name}");
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

#[test]
fn every_example_look_reads_as_a_skin_that_mixes_in_srgb() {
    let mut failures = Vec::new();
    for name in common::example_looks() {
        let raw = common::read(&common::examples().join(&name).join("look.json"));
        let module = upgrade_legacy_module(&raw).unwrap();
        let skin = match decode_skin(&raw) {
            Ok(skin) => skin,
            Err(error) => {
                failures.push(format!("{name} reads: {error}"));
                continue;
            }
        };
        assert_eq!(skin.mix_space, Some(MixSpace::Srgb), "{name}");
        assert_eq!(skin.id, module.id, "{name}");
        assert_eq!(skin.passes.len(), 1, "{name}");
        let pass = &skin.passes[0];
        let kind = match module.targets[0].backend {
            Backend::Wgsl => PassKind::Wgsl,
            Backend::Metal => PassKind::Metal,
            _ => PassKind::WebFrame,
        };
        assert_eq!(pass.kind, kind, "{name}");
        assert_eq!(pass.entry, module.targets[0].entry, "{name}");
        assert_eq!(pass.uses, module.targets[0].spices, "{name}");
        assert_eq!(skin.params.len(), module.params.len(), "{name}");
        match bundle_skin_from_json(&raw) {
            Ok(package) => {
                let back = &package.modules[&module.id];
                assert_eq!(back.targets[0].entry, module.targets[0].entry, "{name}");
                assert_eq!(back.targets[0].spices, module.targets[0].spices, "{name}");
            }
            Err(error) => failures.push(format!("{name} lowers: {error}")),
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

#[test]
fn every_example_board_reads_as_a_skin_of_its_canvases() {
    for path in common::example_boards() {
        let raw = common::read(&path);
        let shown = path.display();
        let board = Board::from_json(&raw).unwrap();
        let skin = decode_skin(&raw).unwrap_or_else(|error| panic!("{shown}: {error}"));
        let drawing: Vec<_> = board.canvases.iter().filter(|canvas| canvas.look.is_some() || canvas.url.is_some()).collect();
        assert_eq!(skin.passes.len(), drawing.len(), "{shown}");
        for (pass, canvas) in skin.passes.iter().zip(&drawing) {
            match &canvas.look {
                Some(look) => {
                    assert_eq!(pass.kind, PassKind::Skin, "{shown}");
                    assert_eq!(pass.reference.as_deref(), Some(look.as_str()), "{shown}");
                    assert_eq!(pass.pin, canvas.dials.clone().unwrap_or_default(), "{shown}");
                }
                None => {
                    assert_eq!(pass.kind, PassKind::WebFrame, "{shown}");
                    assert_eq!(pass.entry, canvas.url, "{shown}");
                }
            }
            assert_eq!(pass.extra.get("size"), Some(&Value::from(canvas.size.clone())), "{shown}");
            assert_eq!(pass.extra.get("position"), Some(&Value::from(canvas.position.clone())), "{shown}");
        }
        assert!(skin.validate().is_ok(), "{shown}: {:#?}", skin.validate().problems);

        // The test reads each look a canvas names (relative to the board); the lowering reads nothing.
        let folder = path.parent().unwrap().to_path_buf();
        let resolve = |reference: &str| -> Option<ModuleManifest> {
            let raw = std::fs::read_to_string(folder.join(reference).join("look.json")).ok()?;
            upgrade_legacy_module(&raw).ok()
        };
        let package = bundle_skin_from_json_with(&raw, &resolve).unwrap_or_else(|error| panic!("{shown}: {error}"));
        assert!(package.document.node(&package.document.output.node).is_some(), "{shown}");
        for pass in &skin.passes {
            let node = package.document.node(&pass.id).unwrap();
            if pass.kind != PassKind::Skin {
                continue;
            }
            assert_eq!(node.params, pass.pin, "{shown}");
            let reference = pass.reference.as_deref().unwrap();
            if folder.join(reference).join("look.json").is_file() {
                assert!(package.modules.contains_key(&node.module), "{shown}: node {} uses {}", node.id, node.module);
            }
        }
        assert_eq!(package.unknown[RECIPE_KEY], skin.to_value(), "{shown}");
    }
}

#[test]
fn a_book_reads_as_a_brushwork_skin_in_cast_order() {
    let skin = decode_skin(BOOK).unwrap_or_else(|error| panic!("{error}"));
    assert_eq!((skin.id.as_str(), skin.name.as_str()), ("the-gull", "The Gull"));
    assert_eq!(skin.effective_runtime_class(), RuntimeClass::Brushwork);
    assert_eq!(skin.passes.len(), 1);
    assert_eq!(skin.passes[0].kind, PassKind::Brushwork);
    let cast: Vec<&str> = skin.layers.iter().map(|layer| layer.id.as_str()).collect();
    assert_eq!(cast, ["sky", "gull", "boat"]);
    assert_eq!(skin.layers[0].extra.get("dots"), Some(&json!(1200)));
    assert_eq!(skin.layers[1].extra["transition"]["change"]["kind"], json!("River"));
    let scenes: Vec<(&str, Option<&str>)> =
        skin.scenes.iter().map(|scene| (scene.id.as_str(), scene.label.as_deref())).collect();
    assert_eq!(scenes, [("scene-1", Some("Dawn")), ("scene-2", Some("Night"))]);
    assert_eq!(skin.scenes[0].extra["holds"]["gull"]["size"], json!(0.2));
    assert_eq!(skin.extra.get("palette"), Some(&json!({ "sea": "#1d3fbb" })));
    assert_eq!(skin.extra.get("cover"), Some(&json!("kept")));
    let check = skin.validate();
    assert!(check.is_ok(), "{:#?}", check.problems);

    let package = lowered(BOOK);
    let module = &package.modules["the-gull"];
    assert_eq!(module.targets[0].backend, Backend::Compute);
    assert_eq!(module.targets[0].capability.as_deref(), Some("brushwork"));
    let layers: Vec<&str> = module.layers.iter().flatten().map(|layer| layer.id.as_str()).collect();
    assert_eq!(layers, ["sky", "gull", "boat"]);
    assert_eq!(package.document.scenes.len(), 2);
    assert_eq!(package.unknown[RECIPE_KEY], skin.to_value());
    let problems = closure_problems(package, RuntimeClass::Brushwork);
    assert!(problems.is_empty(), "{problems:#?}");
}
