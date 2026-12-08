//! A canonical skin lowered to the `.dotwork` package skin (`bundle_skin_from_json`, `Skin::lower`),
//! `skin_warnings_json`, and the edge decoders (`decode_skin`) over every example look, every module,
//! every example board and a brushwork book; and the same skins read by the pure core IR
//! (`dotwork_runtime::core::Skin`): `Skin::to_core` equals what the core reads from the file, and what a host
//! saves from its core skin reads back strictly.

mod common;

use dotwork_runtime::schema::skin::{self, decode_skin, MixSpace, PassKind};
use dotwork_runtime::schema::{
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
        capabilities: None,
        scripts: Vec::new(),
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
    {
      "name": "Dawn",
      "holds": {
        "sky": { "at": [0.5, 0.2] },
        "gull": { "at": [0.3, 0.4], "size": 0.2, "children": { "wing-r": { "at": [0.1, 0.0] }, "wing-l": { "at": [-0.1, 0.0] } } }
      }
    },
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
    assert_eq!(inputs.len(), 2);
    assert_eq!(
        (inputs[0].id.as_str(), inputs[0].kind.as_deref(), inputs[0].port.as_deref()),
        ("tap", Some("trigger"), Some("signal"))
    );
    assert_eq!(
        (inputs[1].id.as_str(), inputs[1].kind.as_deref(), inputs[1].port.as_deref()),
        ("scroll", Some("scalar"), Some("signal"))
    );
    assert_eq!(module.presets.keys().collect::<Vec<_>>(), ["currents-classic", "cyan-wake", "amber-dusk"]);
    assert_eq!(module.states.as_deref().unwrap_or_default().len(), 5);
    let transitions = module.transitions.as_deref().unwrap_or_default();
    assert_eq!(transitions.len(), 2);
    assert_eq!(transitions[0].curve.as_deref(), Some("spring(0)"));
    assert_eq!(transitions[0].duration, Some(2.4));
    assert_eq!(transitions[0].when.as_deref(), Some("tap"));
    assert_eq!(transitions[0].unknown.get("motion"), Some(&json!({ "kind": "spring", "duration": 2.4, "bounce": 0.0 })));
    let layers = module.layers.as_deref().unwrap_or_default();
    assert_eq!(layers[0].dials, Some(vec!["stir".to_string()]));
    assert_eq!(layers[1].id, "scroll_sweep");
    assert_eq!(module.extra.as_ref().and_then(|extra| extra.get("sizes")), Some(&json!(["1:1", "4:5", "9:16"])));

    let interface = &document.interface;
    assert_eq!(interface.params.len(), 30, "every param but the hidden stir");
    assert!(interface.params.iter().all(|param| param.target.node == "main" && param.target.param == param.id));
    let roles: Vec<&str> = interface.roles.iter().map(|role| role.role.as_str()).collect();
    assert_eq!(roles, ["chrome", "accent", "ink", "paper"]);
    assert_eq!(interface.cues.iter().map(|cue| cue.id.as_str()).collect::<Vec<_>>(), ["tap"]);
    assert_eq!(interface.drivers.iter().map(|d| d.id.as_str()).collect::<Vec<_>>(), ["scroll"]);
    assert_eq!(document.cues[0].action.action, "trigger_input");
    assert_eq!(document.cues[0].action.node.as_deref(), Some("main"));
    assert_eq!(document.cues[0].action.input.as_deref(), Some("tap"));

    let scenes: Vec<&str> = document.scenes.iter().map(|scene| scene.id.as_str()).collect();
    assert_eq!(
        scenes,
        [
            "currents-classic",
            "cyan-wake",
            "amber-dusk",
            "state-water-calm",
            "state-water-stirred",
            "state-scroll_sweep-scroll_start",
            "state-scroll_sweep-scroll_mid",
            "state-scroll_sweep-scroll_end"
        ]
    );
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
    assert_eq!(package.recipe.as_ref(), Some(&canonical.to_value()));
    assert_eq!(skin::Skin::from_value(package.recipe.as_ref().expect("recipe").clone()).unwrap(), canonical);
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
        for ((id, preset), (_, original)) in back.presets.iter().zip(module.presets.iter()) {
            assert_eq!(preset.unknown, original.unknown, "{name}/{id}: preset keys");
        }
        assert_eq!(back.extra.clone().unwrap_or_default(), module.extra.clone().unwrap_or_default(), "{name}: extra");
        assert_eq!(back.unknown, module.unknown, "{name}: unknown keys");
        assert_eq!(back.stages, module.stages, "{name}: stages");
        assert_eq!(back.sizing, module.sizing, "{name}: sizing");
        assert_eq!(back.pipeline, module.pipeline, "{name}: pipeline");
        if module.temporal != Temporal::Clockless {
            assert_eq!(back.temporal, module.temporal, "{name}: temporal");
        }
        assert_eq!(package.recipe, Some(skin.to_value()), "{name}");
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
        assert_eq!(package.recipe, Some(skin.to_value()), "{shown}");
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
    // Holds keep book order (an object would sort gull before sky), children too.
    let holds = &skin.scenes[0].extra["holds"];
    assert_eq!((&holds[0][0], &holds[1][0]), (&json!("sky"), &json!("gull")));
    assert_eq!(holds[1][1]["size"], json!(0.2));
    assert_eq!(holds[1][1]["children"], json!([["wing-r", { "at": [0.1, 0.0] }], ["wing-l", { "at": [-0.1, 0.0] }]]));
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
    assert_eq!(package.document.scenes[0].unknown["holds"], *holds, "the lowered scene keeps them in order");
    assert_eq!(package.recipe, Some(skin.to_value()));
    let recipe = skin::Skin::from_value(package.recipe.as_ref().expect("recipe").clone()).unwrap();
    assert_eq!(recipe.scenes[0].extra["holds"], *holds, "and so does the recipe, read back");
    let problems = closure_problems(package, RuntimeClass::Brushwork);
    assert!(problems.is_empty(), "{problems:#?}");

    // In the core IR it is what the core reads from the skin's file; saved by a host, it reads back as
    // it was.
    let core = skin.to_core().unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(core, dotwork_runtime::core::Skin::from_json_str(&skin.to_json()).unwrap());
    assert_eq!(core.layers.iter().map(|layer| layer.id.as_str()).collect::<Vec<_>>(), cast);
    assert_eq!(core.scenes[0].extra["extra"]["holds"], *holds);
    assert_eq!(saved_by_host(&core), skin);
}

#[test]
fn a_modules_metadata_and_unknown_keys_come_back_when_it_lowers() {
    let raw = r##"{
      "schema": "render-module/v2",
      "id": "tiles",
      "name": "Tiles",
      "temporal": "stepped",
      "targets": [{ "backend": "wgsl", "entry": "tiles.wgsl", "libs": ["lt::hash"] }],
      "params": [{ "id": "count", "type": "number", "min": 1, "max": 12, "step": 1, "default": 4 }],
      "presets": { "dense": { "label": "Dense", "values": { "count": 9 }, "swatch": "#222222" } },
      "stages": ["rebake", "live"],
      "sizing": { "native_width": 1080, "native_height": 1350, "bleed": 12 },
      "pipeline": { "resources": [{ "id": "grid", "format": "rgba8_unorm" }], "passes": [{ "id": "draw", "reads": ["grid"] }] },
      "extra": { "sizes": ["1:1", "4:5"], "thumbnail": "tiles.png" },
      "studio": { "pinned": true }
    }"##;
    let module = upgrade_legacy_module(raw).unwrap();
    assert!(module.stages.is_some() && module.sizing.is_some() && module.pipeline.is_some(), "the fixture says them");
    assert_eq!(module.unknown.get("studio"), Some(&json!({ "pinned": true })), "the fixture has an unknown key");
    let skin = decode_skin(raw).unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(skin.extra.get("temporal"), Some(&json!("stepped")));
    assert_eq!(skin.sizes, Some(vec!["1:1".to_string(), "4:5".to_string()]));
    assert_eq!(skin.extra.get("extra"), Some(&json!({ "thumbnail": "tiles.png" })), "the manifest's extra, but sizes");
    assert_eq!(skin.extra.get("studio"), Some(&json!({ "pinned": true })));
    assert_eq!(skin.scenes[0].extra.get("swatch"), Some(&json!("#222222")));
    let package = lowered(raw);
    let back = &package.modules["tiles"];
    assert_eq!(back.temporal, Temporal::Stepped);
    assert_eq!(back.stages, module.stages);
    assert_eq!(back.sizing, module.sizing);
    assert_eq!(back.pipeline, module.pipeline);
    assert_eq!(back.extra, module.extra);
    assert_eq!(back.unknown, module.unknown);
    assert_eq!(back.presets, module.presets);

    // In a skin of more than one pass, the skin's extra keys stay in the recipe, off the modules.
    let mut two: Value = serde_json::from_str(&skin.to_json()).unwrap();
    two["passes"].as_array_mut().unwrap().push(json!({ "id": "glow", "kind": "wgsl", "entry": "glow.wgsl" }));
    two["edges"] = json!([{ "from": "main.out", "to": "glow.source" }]);
    two["output"] = json!("glow.out");
    let package = lowered(&two.to_string());
    for module in package.modules.values() {
        assert!(module.unknown.is_empty() && module.stages.is_none(), "{}", module.id);
        assert_eq!(module.extra.as_ref().and_then(|extra| extra.get("thumbnail")), None, "{}", module.id);
    }
    assert_eq!(package.recipe.as_ref().expect("recipe")["extra"]["studio"], json!({ "pinned": true }));
}

/// A host's core skin saved as a host saves it, as `skin.json`, and read back strictly.
#[track_caller]
fn saved_by_host(core: &dotwork_runtime::core::Skin) -> skin::Skin {
    let text = serde_json::to_string(core).unwrap_or_else(|error| panic!("{error}"));
    skin::Skin::from_json(&text).unwrap_or_else(|error| panic!("{error}"))
}

/// The strict skin in the core IR is what the core reads from the file; what a host saves from that
/// reads back strictly as the same core skin; and the skin read back lowers to the same document,
/// slots and stages. Returns the strict skin, the core skin, and the packages lowered from the saved
/// and the strict skin.
#[track_caller]
fn read_by_both(raw: &str) -> (skin::Skin, dotwork_runtime::core::Skin, Skin, Skin) {
    let strict = skin::Skin::from_json(raw).unwrap_or_else(|error| panic!("{error}"));
    let core = dotwork_runtime::core::Skin::from_json_str(raw).unwrap_or_else(|error| panic!("{error}"));
    let strict_in_core = strict.to_core().unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(strict_in_core, core, "the strict skin in the core IR is what the core reads from the file");
    let back = saved_by_host(&core);
    assert_eq!(back.to_core().unwrap(), core, "a host's save reads back as the same core skin");
    assert_eq!(back.validate(), strict.validate());
    let (crossed, direct) = (back.lower().unwrap(), strict.lower().unwrap());
    assert_eq!(crossed.document, direct.document);
    assert_eq!(crossed.slots, direct.slots);
    assert_eq!(crossed.stages, direct.stages);
    assert_eq!(crossed.modules.keys().collect::<Vec<_>>(), direct.modules.keys().collect::<Vec<_>>());
    (strict, core, crossed, direct)
}

#[test]
fn the_core_and_the_strict_reader_read_currents_the_same() {
    let (strict, core, crossed, direct) = read_by_both(&currents_raw());
    assert_eq!(core.params.len(), 31);
    let public: Vec<&str> = core.params.iter().filter(|param| param.public).map(|param| param.id.as_str()).collect();
    let interface: Vec<&str> = direct.document.interface.params.iter().map(|param| param.id.as_str()).collect();
    assert_eq!(public, interface, "public as the lowered interface has it");
    let stir = core.params.iter().find(|param| param.id == "stir").unwrap();
    assert!(stir.hidden && !stir.public);
    assert_eq!(core.runtime_class, dotwork_runtime::core::RuntimeClass::SandboxedGpu);
    assert_eq!(core.temporal, dotwork_runtime::core::TemporalMode::Continuous);
    assert_eq!(Some(core.sizes.clone()), strict.sizes);
    assert_eq!(core.transitions[0].motion, dotwork_runtime::core::MotionSpec::Spring { duration: 2.4, bounce: 0.0, delay: 0.0 });
    assert_eq!(core.passes[0].uses, ["lt::hash", "lt::noise"]);
    assert!(core.extra.is_empty() && core.passes[0].extra.is_empty());
    // The output's written defaults (`"scale": 1.0`) cross as defaults, so only the module targets'
    // `scale` differs; params and transitions don't.
    assert_eq!(crossed.modules["currents"].params, direct.modules["currents"].params);
    assert_eq!(crossed.modules["currents"].transitions, direct.modules["currents"].transitions);
}

#[test]
fn the_core_and_the_strict_reader_read_a_sub_skin_composition_the_same() {
    let (_, core, crossed, direct) = read_by_both(&riso().to_string());
    assert_eq!(core.runtime_class, dotwork_runtime::core::RuntimeClass::Brushwork);
    assert_eq!(core.edges.len(), 5);
    assert_eq!((core.edges[2].from.as_str(), core.edges[2].to.as_str()), ("cutout.out", "paint-bake.mask"));
    assert_eq!(core.passes[0].stage, dotwork_runtime::core::PassStage::Prepare);
    assert_eq!(core.passes[0].op.as_deref(), Some("foreground-cutout"));
    let finish = &core.passes[4];
    assert_eq!(finish.kind, dotwork_runtime::core::PassKind::Skin);
    assert_eq!(finish.reference.as_deref(), Some("skins/riso-print"));
    assert_eq!(finish.slots.get("source").map(String::as_str), Some("paint.out"));
    assert_eq!(finish.roles.get("paper").map(String::as_str), Some("$root.paper"));
    let promoted = dotwork_runtime::core::ExposeAs { name: "printShift".to_string(), sweet: Some(vec![json!(0), json!(2.5)]), extra: Map::new() };
    assert_eq!(finish.expose.get("misregister"), Some(&dotwork_runtime::core::Expose::As(promoted)));
    assert_eq!(finish.expose.get("grain").map(dotwork_runtime::core::Expose::id), Some("finish.grain"));
    assert_eq!(finish.pin.get("halftoneMode"), Some(&json!("round")));
    assert_eq!(core.slots[1].max_chars, Some(48));
    assert!(core.slots[0].required && core.slots[1].live);
    assert_eq!(core.params[2].cost, dotwork_runtime::core::ParamCost::Bake);
    assert_eq!(crossed.modules, direct.modules);
}

#[test]
fn the_core_and_the_strict_reader_read_a_feedback_pipeline_the_same() {
    let (_, core, crossed, direct) = read_by_both(&trails().to_string());
    let sim = &core.passes[0];
    assert!(sim.feedback);
    assert_eq!((sim.on_resize, sim.warmup_frames), (dotwork_runtime::core::FeedbackResize::Resample, 120));
    let output = sim.output.as_ref().map(|output| (output.id.as_str(), output.format.as_str(), output.scale));
    assert_eq!(output, Some(("state", "rgba16_float", 0.5)));
    assert_eq!(core.passes[1].color_space, Some(dotwork_runtime::core::ColorSpace::Linear));
    assert_eq!((core.edges[0].from.as_str(), core.edges[0].to.as_str()), ("sim.state", "show.field"));
    assert_eq!(core.mix_space, dotwork_runtime::core::ColorMixSpace::Srgb);
    assert_eq!(crossed.modules, direct.modules);
}

#[test]
fn what_a_host_saves_beyond_the_skin_format_is_refused_strictly() {
    let mut core = dotwork_runtime::core::Skin::from_json_str(&trails().to_string()).unwrap();
    core.extra.insert("colour".to_string(), json!("red"));
    let text = serde_json::to_string(&core).unwrap();
    assert!(skin::Skin::from_json(&text).is_err(), "a key dotwork.skin/v1 doesn't declare");
    core.extra.remove("colour");
    core.extra.insert("extra".to_string(), json!({ "colour": "red" }));
    let back = saved_by_host(&core);
    assert_eq!(back.extra.get("colour"), Some(&json!("red")), "an extra object is the skin's extra");
    assert_eq!(back.to_core().unwrap(), core);
}

#[test]
fn a_look_or_module_the_core_decodes_saves_as_a_skin_that_validates_and_lowers() {
    let look = r#"{
      "format": "dotwork.look",
      "version": 1,
      "name": "Specks",
      "outputs": [{ "kind": "metal", "entry": "outputs/metal/look.metal", "continuous": true }],
      "dials": [
        { "id": "count", "type": "number", "min": 1, "max": 100, "step": 1, "default": 42, "help": "How many specks." },
        { "id": "drift", "type": "number", "min": 0, "max": 1, "step": 0.1, "default": 0.5, "hidden": true }
      ]
    }"#;
    let core = dotwork_runtime::core::Skin::from_json_str(look).unwrap_or_else(|error| panic!("{error}"));
    assert!(core.capabilities.is_empty(), "the metal pass says metal; no capability token for it");
    assert_eq!(core.passes[0].color_space, Some(dotwork_runtime::core::ColorSpace::Srgb));
    let back = saved_by_host(&core);
    let check = back.validate();
    assert!(check.is_ok(), "{:#?}", check.problems);
    let pass = &back.passes[0];
    assert_eq!(pass.kind, PassKind::Metal);
    assert_eq!(pass.entry.as_deref(), Some("outputs/metal/look.metal"));
    assert_eq!(pass.color_space, Some(skin::ColorSpace::Srgb), "on the pass, where the format has it");
    assert_eq!(back.mix_space, Some(MixSpace::Srgb));
    assert_eq!(back.params[0].help.as_deref(), Some("How many specks."));
    assert_eq!((back.params[0].public, back.params[1].public), (Some(true), Some(false)), "public unless hidden");
    assert_eq!(back.to_core().unwrap(), core, "and it is the same core skin");
    let package = back.lower().unwrap_or_else(|error| panic!("{error}"));
    let target = &package.modules["specks"].targets[0];
    assert_eq!(target.backend, Backend::Metal);
    assert_eq!(target.entry.as_deref(), Some("outputs/metal/look.metal"));
    let interface: Vec<&str> = package.document.interface.params.iter().map(|param| param.id.as_str()).collect();
    assert_eq!(interface, ["count"]);

    // A module param's keys a skin's param doesn't declare (its press policy) go under its extra object.
    let module = r#"{
      "schema": "render-module/v2",
      "id": "glints",
      "name": "Glints",
      "temporal": "continuous",
      "targets": [{ "backend": "wgsl", "entry": "glints.wgsl", "libs": ["lt::hash"] }],
      "params": [
        {
          "id": "spread", "type": "number", "min": 0, "max": 1, "step": 0.05, "default": 0.5,
          "press": { "policy": "sweet_range", "min": 0.2, "max": 0.8 }
        }
      ],
      "presets": { "calm": { "label": "Calm", "values": { "spread": 0.3 } } }
    }"#;
    let core = dotwork_runtime::core::Skin::from_json_str(module).unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(core.params[0].extra["extra"]["press"]["policy"], json!("sweet_range"));
    let back = saved_by_host(&core);
    let check = back.validate();
    assert!(check.is_ok(), "{:#?}", check.problems);
    assert_eq!(back.params[0].extra.get("press"), Some(&json!({ "policy": "sweet_range", "min": 0.2, "max": 0.8 })));
    assert_eq!(back.params[0].sweet, Some(vec![json!(0.2), json!(0.8)]));
    assert_eq!(back.to_core().unwrap(), core);
    let package = back.lower().unwrap_or_else(|error| panic!("{error}"));
    let spread = package.modules["glints"].param("spread").unwrap();
    assert_eq!(spread.press.as_ref().map(|press| (press.min, press.max)), Some((Some(0.2), Some(0.8))));
    assert_eq!(package.document.scenes[0].id, "calm");
}

/// Motions as authored skins write them: a curve and a fluid motion that take their parent's duration,
/// a cut after a delay; and params with `help` and an `extra` object (where the module upgrade keeps a
/// press policy).
fn tidal() -> Value {
    json!({
        "format": "dotwork.skin",
        "version": 1,
        "id": "tidal",
        "name": "Tidal",
        "temporal": "continuous",
        "capabilities": ["wgsl"],
        "params": [
            {
                "id": "level", "type": "number", "min": 0, "max": 1, "step": 0.05, "default": 0.5,
                "help": "How high the water stands.",
                "extra": { "press": { "policy": "sweet_range", "min": 0.2, "max": 0.8 } }
            },
            { "id": "ink", "type": "color", "role": "ink", "default": "#1d3fbb", "help": "The water's colour." }
        ],
        "layers": [{ "id": "water", "owns": ["level"], "initial": "calm" }],
        "states": [
            { "id": "calm", "layer": "water", "values": { "level": 0.3 } },
            { "id": "storm", "layer": "water", "values": { "level": 0.9 } }
        ],
        "transitions": [
            { "from": "calm", "to": "storm", "layer": "water", "motion": { "kind": "curve", "curve": "easeOut", "delay": 0.1 } },
            { "from": "storm", "to": "calm", "layer": "water", "motion": { "kind": "cut", "delay": 0.4 } }
        ],
        "defaultTransitions": {
            "enter": { "kind": "fluid", "field": "tide" },
            "change": { "kind": "spring", "duration": 1.2, "bounce": 0.1 }
        },
        "scenes": [
            {
                "id": "dawn", "label": "Dawn", "params": { "level": 0.4 }, "states": { "water": "calm" },
                "transition": { "change": { "kind": "curve", "curve": "easeInOut", "duration": 0.8 } }
            }
        ],
        "passes": [{ "id": "main", "kind": "wgsl", "entry": "tidal.wgsl" }]
    })
}

#[test]
fn inherited_durations_a_delayed_cut_and_param_extras_cross_to_the_core_and_back() {
    use dotwork_runtime::core::MotionSpec as Motion;

    let (strict, core, saved, direct) = read_by_both(&tidal().to_string());
    assert_eq!(core.transitions[0].motion, Motion::CurveInheritingDuration { curve: "easeOut".to_string(), delay: 0.1 });
    assert_eq!(core.transitions[1].motion, Motion::DelayedCut { delay: 0.4 });
    let defaults = core.default_transitions.as_ref().unwrap();
    assert_eq!(defaults.enter, Motion::FluidInheritingDuration { field: "tide".to_string(), delay: 0.0 });
    assert_eq!(defaults.change, Motion::Spring { duration: 1.2, bounce: 0.1, delay: 0.0 });
    let dawn = core.scenes[0].transition.as_ref().map(|slots| &slots.change);
    assert_eq!(dawn, Some(&Motion::Curve { curve: "easeInOut".to_string(), duration: 0.8, delay: 0.0 }));
    assert_eq!(core.params[0].extra["help"], json!("How high the water stands."));
    assert_eq!(core.params[0].extra["extra"]["press"]["policy"], json!("sweet_range"));
    assert_eq!(core.params[1].extra.keys().collect::<Vec<_>>(), ["help"]);

    // A host's save writes each as the format says it, and both readers read it back as it was.
    let written = serde_json::to_value(&core).unwrap();
    assert_eq!(written["transitions"][0]["motion"], json!({ "kind": "curve", "curve": "easeOut", "delay": 0.1 }));
    assert_eq!(written["transitions"][1]["motion"], json!({ "kind": "cut", "delay": 0.4 }));
    assert_eq!(written["defaultTransitions"]["enter"], json!({ "kind": "fluid", "field": "tide" }));
    assert_eq!(written["params"][0]["extra"], tidal()["params"][0]["extra"]);
    assert_eq!(written["params"][1]["help"], json!("The water's colour."));
    assert_eq!(dotwork_runtime::core::Skin::from_value(written.clone()).unwrap(), core, "the core reads its own save back");
    let back = skin::Skin::from_value(written).unwrap();
    assert_eq!(back.transitions, strict.transitions, "the strict reader reads the motions as authored");
    assert_eq!(back.default_transitions, strict.default_transitions);
    assert_eq!((&back.params[0].help, &back.params[0].extra), (&strict.params[0].help, &strict.params[0].extra));
    assert_eq!(back.params[1].help, strict.params[1].help);

    // Lowered, a transition keeps its motion as written: the curve with no duration of its own, the cut
    // its delay.
    let transitions = direct.modules["tidal"].transitions.as_deref().unwrap_or_default();
    assert_eq!((transitions[0].duration, transitions[0].curve.as_deref()), (None, Some("easeOut")));
    assert_eq!(transitions[0].unknown["motion"], json!({ "kind": "curve", "curve": "easeOut", "delay": 0.1 }));
    assert_eq!(transitions[1].duration, Some(0.0));
    assert_eq!(transitions[1].unknown["motion"], json!({ "kind": "cut", "delay": 0.4 }));
    assert_eq!(saved.modules, direct.modules);
}
