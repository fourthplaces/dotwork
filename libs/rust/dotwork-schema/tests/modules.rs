//! render-module manifests: every module in libs/render-host reads and writes back what it read, and
//! the upgrades (render-module/v1 and LayerThing looks to render-module/v2) agree with the hand-ported
//! v2 modules beside them.

mod common;

use dotwork_schema::{
    module_wire_value, upgrade_legacy_module, upgrade_legacy_module_json, upgrade_project, upgrade_project_file,
    upgrade_project_json, Backend, BlendStop, CostTier, ModuleManifest, ParamCost, PortRef, PressKind, PressPolicy, SchemaError, SlotKind,
    Temporal, BOARD_PROJECT_TITLE, MODULE_SCHEMA, RENDER_DOCUMENT_SCHEMA, RENDER_PROJECT_SCHEMA, UNRECOGNIZED_PROJECT,
};
use serde_json::{json, Value};

fn module(folder: &str) -> ModuleManifest {
    let path = common::modules_dir().join(folder).join("module.json");
    ModuleManifest::from_json(&common::read(&path)).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

fn upgraded_module(folder: &str) -> ModuleManifest {
    let path = common::modules_dir().join(folder).join("module.json");
    upgrade_legacy_module(&common::read(&path)).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

fn upgraded_look(name: &str) -> ModuleManifest {
    let path = common::examples().join(name).join("look.json");
    upgrade_legacy_module(&common::read(&path)).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

fn preset_keys(module: &ModuleManifest) -> Vec<&str> {
    module.presets.keys().collect()
}

/// Every place where `wider` doesn't say what `said` says (`wider` may say more).
fn said_the_same(wider: &Value, said: &Value, path: &str, out: &mut Vec<String>) {
    match (wider, said) {
        (Value::Object(wide), Value::Object(fields)) => {
            for (key, value) in fields {
                let at = format!("{path}.{key}");
                match wide.get(key) {
                    Some(found) => said_the_same(found, value, &at, out),
                    None => out.push(format!("{at} is gone")),
                }
            }
        }
        (Value::Array(wide), Value::Array(items)) if wide.len() == items.len() => {
            for (index, (found, value)) in wide.iter().zip(items).enumerate() {
                said_the_same(found, value, &format!("{path}[{index}]"), out);
            }
        }
        _ if common::same_json(wider, said) => {}
        _ => out.push(format!("{path}: {said} became {wider}")),
    }
}

#[test]
fn every_v2_module_writes_back_what_it_read() {
    let files = common::module_files();
    assert_eq!(files.len(), 8);
    let mut v2 = 0;
    for path in files {
        let text = common::read(&path);
        let raw: Value = serde_json::from_str(&text).unwrap();
        if raw["schema"] != json!(MODULE_SCHEMA) {
            continue;
        }
        v2 += 1;
        let module = ModuleManifest::from_json(&text).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
        assert!(module.unknown.is_empty(), "{}: {:?}", path.display(), module.unknown);
        let written = serde_json::to_value(&module).unwrap();
        common::assert_same_json(&written, &raw);
        assert_eq!(ModuleManifest::from_json(&module.to_json()).unwrap(), module, "{}", path.display());
        // A v2 manifest upgrades to itself plus the runtime's defaults: everything it says stays as it
        // said it, and upgrading again changes nothing.
        let upgraded = upgrade_legacy_module(&text).unwrap();
        let upgraded_value = serde_json::to_value(&upgraded).unwrap();
        let mut changed = Vec::new();
        said_the_same(&upgraded_value, &raw, "", &mut changed);
        assert!(changed.is_empty(), "{}: the upgrade changed {changed:?}", path.display());
        assert_eq!(upgrade_legacy_module(&upgraded.to_json()).unwrap(), upgraded, "{}", path.display());
        assert!(upgraded.params.iter().all(|param| param.cost.is_some() && param.hidden.is_some() && param.press.is_some()));
        assert!(upgraded.transitions.iter().flatten().all(|t| t.duration.is_some() && t.interruptible.is_some()));
    }
    assert_eq!(v2, 6);
    // specks-wgsl's `sizing` is read as what it is.
    let sizing = module("specks-wgsl").sizing.expect("sizing");
    assert_eq!((sizing.native_width, sizing.native_height), (Some(1080.0), Some(1080.0)));
    assert_eq!(sizing.physical_scale_mm_per_px, Some(0.0846666667));
}

#[test]
fn presets_keep_the_order_they_were_written_in() {
    let tide = module("tide-wgsl");
    assert_eq!(preset_keys(&tide), ["amber-indigo", "emerald-mist", "blush-plum"]);
    assert_eq!(tide.presets.get("emerald-mist").unwrap().label.as_deref(), Some("Emerald Mist"));
    assert_eq!(tide.presets.get("emerald-mist").unwrap().values["bands"], json!(12));
    let poster = module("poster");
    assert_eq!(preset_keys(&poster), ["swiss-cream", "obsidian-gold", "cobalt-specimen"]);
    // And through writing.
    assert_eq!(preset_keys(&ModuleManifest::from_json(&tide.to_json()).unwrap()), preset_keys(&tide));
    let text = tide.to_json();
    let at = |key: &str| text.find(key).unwrap();
    assert!(at("amber-indigo") < at("emerald-mist") && at("emerald-mist") < at("blush-plum"));
    // Through the upgrade too.
    assert_eq!(preset_keys(&upgraded_module("riso-print")), ["editorial", "particle-press", "punk-zine", "quiet-book"]);
    assert_eq!(preset_keys(&upgraded_module("pop")), ["editorial", "midnight", "fine-grid"]);
}

#[test]
fn typed_fields_read_their_shapes() {
    let tide = module("tide-wgsl");
    assert_eq!(tide.temporal, Temporal::Continuous);
    let wgsl = tide.target(&Backend::Wgsl).unwrap();
    assert_eq!(wgsl.entry.as_deref(), Some("shader.wgsl"));
    assert_eq!(wgsl.libs, Some(vec!["lt::hash".to_string(), "lt::noise".to_string(), "lt::color".to_string()]));
    assert_eq!(tide.param("bands").unwrap().press, Some(PressPolicy::sweet_range(6.0, 14.0)));
    assert_eq!(tide.param("seed").unwrap().press, Some(PressPolicy::new(PressKind::Rollable)));
    let page = &tide.layers.as_ref().unwrap()[2];
    assert_eq!(page.owned(), ["tilt"]);
    let stops: Vec<(f64, &str)> = page.blend.as_ref().unwrap().stops.iter().filter_map(BlendStop::stop).collect();
    assert_eq!(stops, [(0.0, "flat"), (1.0, "steep")]);

    let poster = module("poster");
    let plugin = poster.target(&Backend::Plugin).unwrap();
    assert_eq!(plugin.runtime.as_deref(), Some("poster-canvas/v1"));
    assert_eq!(poster.inputs.as_ref().unwrap()[1].kind.as_deref(), Some("text"));

    // Words this build doesn't know read, and write back as they were.
    let odd: ModuleManifest = serde_json::from_value(json!({
        "schema": "render-module/v2", "id": "odd", "name": "Odd", "temporal": "tidal",
        "targets": [{ "backend": "vulkan", "entry": "x.spv" }],
        "params": [
            { "id": "a", "type": "quaternion", "default": [0, 0, 0, 1], "cost": "prepare" },
            { "id": "b", "type": "number", "default": 0, "cost": { "custom": "network" }, "press": { "policy": "loaded", "dice": 3 } }
        ]
    }))
    .unwrap();
    assert_eq!(odd.temporal, Temporal::Other("tidal".into()));
    assert_eq!(odd.targets[0].backend, Backend::Other("vulkan".into()));
    assert_eq!(odd.params[0].cost, Some(ParamCost::Tier(CostTier::Prepare)));
    assert_eq!(odd.params[1].cost, Some(ParamCost::Custom { custom: "network".into() }));
    let press = odd.params[1].press.as_ref().unwrap();
    assert_eq!(press.policy, PressKind::Other("loaded".into()));
    assert_eq!(press.unknown.get("dice"), Some(&json!(3)));
    assert_eq!(serde_json::to_value(&odd).unwrap()["params"][0]["type"], json!("quaternion"));
    assert_eq!(ParamCost::from_word("rebake"), ParamCost::Tier(CostTier::Rebake));
    assert_eq!(ParamCost::from_word("slow"), ParamCost::Custom { custom: "slow".into() });
}

#[test]
fn v1_pop_upgrades_to_v2() {
    let pop = upgraded_module("pop");
    assert_eq!(pop.schema, MODULE_SCHEMA);
    assert_eq!(pop.id, "layerthing-pop");
    // A v1 manifest has no `temporal`; pop's transitions take time, so it needs a clock.
    assert_eq!(pop.temporal, Temporal::Continuous);
    assert_eq!(pop.param("cells").unwrap().press, Some(PressPolicy::sweet_range(6.0, 16.0)));
    assert_eq!(pop.param("wobble").unwrap().press, Some(PressPolicy::sweet_range(0.1, 0.65)));
    assert_eq!(
        pop.param("paper").unwrap().press,
        Some(PressPolicy::sweet_palette(vec!["#f4f1ea".into(), "#1b1a1f".into(), "#eef0ec".into(), "#f7ecd9".into()]))
    );
    assert_eq!(pop.param("seed").unwrap().press, Some(PressPolicy::new(PressKind::Rollable)));
    // A param with no sweet spot is fixed; every param is shown unless it says otherwise.
    assert_eq!(pop.param("open").unwrap().press, Some(PressPolicy::new(PressKind::Fixed)));
    assert_eq!(pop.param("open").unwrap().hidden, Some(true));
    assert_eq!(pop.param("cells").unwrap().hidden, Some(false));
    assert!(pop.params.iter().all(|param| !param.unknown.contains_key("validRange")));
    // v1 layers keep `params`, which a host reads when `dials` is missing.
    let layer = &pop.layers.as_ref().unwrap()[0];
    assert_eq!(layer.params, Some(vec!["open".to_string()]));
    assert_eq!(layer.owned(), ["open"]);
    // Transitions that don't say are interruptible.
    assert!(pop.transitions.as_ref().unwrap().iter().all(|t| t.interruptible == Some(true)));
    // shaderLibs go to the webgl2 target only, and stay where they were.
    assert_eq!(pop.target(&Backend::Webgl2).unwrap().libs, Some(vec!["hash.glsl".to_string(), "noise.glsl".to_string()]));
    assert_eq!(pop.target(&Backend::Metal).unwrap().libs, None);
    assert_eq!(pop.unknown.get("shaderLibs"), Some(&json!(["hash.glsl", "noise.glsl"])));
    assert_eq!(pop.stages, Some(vec!["field".to_string(), "final".to_string()]));
    let tap = &pop.inputs.as_ref().unwrap()[0];
    assert_eq!((tap.kind.as_deref(), tap.port.as_deref(), tap.required), (Some("trigger"), Some("signal"), Some(false)));
    assert_eq!((tap.format.as_ref(), tap.slot.as_ref()), (None, None));
    assert!(!tap.unknown.contains_key("type"));
    let out = &pop.outputs.as_ref().unwrap()[0];
    assert_eq!(
        (out.id.as_str(), out.label.as_deref(), out.port.as_deref(), out.format.as_deref(), out.role.as_deref()),
        ("out", Some("Output"), Some("surface"), Some("rgba8_unorm"), Some("color"))
    );
    assert!(pop.params.iter().all(|param| param.cost == Some(ParamCost::Tier(CostTier::Live))));
    assert_eq!(pop.unknown.keys().collect::<Vec<_>>(), ["shaderLibs"]);

    // The JSON form is the module in the old upgrade's wire shape, and reads back to that same shape.
    let text = upgrade_legacy_module_json(&common::read(&common::modules_dir().join("pop/module.json"))).unwrap();
    let wire: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(wire, module_wire_value(&pop));
    assert_eq!(module_wire_value(&ModuleManifest::from_json(&text).unwrap()), wire);
    assert_eq!(wire["layers"][0]["dials"], json!([]));
    assert_eq!(wire["targets"][1]["spices"], json!([]));
}

#[test]
fn v1_riso_print_upgrades_to_v2() {
    let riso = upgraded_module("riso-print");
    assert_eq!(riso.temporal, Temporal::Clockless);
    let ports: Vec<(&str, Option<&str>, Option<&str>)> = riso
        .inputs
        .as_ref()
        .unwrap()
        .iter()
        .map(|input| (input.id.as_str(), input.kind.as_deref(), input.port.as_deref()))
        .collect();
    // Surfaces say what they hold with `role` and `slot`, not `kind`.
    assert_eq!(
        ports,
        [("source", None, Some("surface")), ("mask", None, Some("surface")), ("headline", None, Some("surface"))]
    );
    let inputs = riso.inputs.as_ref().unwrap();
    // The image is a colour surface, the mask a matte one and the headline a text one, each a slot a
    // host fills.
    let surfaces: Vec<(Option<&str>, Option<&str>, Option<SlotKind>)> = inputs
        .iter()
        .map(|input| (input.format.as_deref(), input.role.as_deref(), input.slot.as_ref().map(|slot| slot.kind.clone())))
        .collect();
    assert_eq!(
        surfaces,
        [
            (Some("rgba8_unorm"), Some("color"), Some(SlotKind::Image)),
            (Some("rgba8_unorm"), Some("matte"), Some(SlotKind::Mask)),
            (Some("rgba8_unorm"), Some("text"), Some(SlotKind::Text)),
        ]
    );
    assert!(inputs.iter().all(|input| input.required == Some(false) && !input.unknown.contains_key("type")), "{inputs:?}");
    // The headline's old default is its text slot's placeholder, and stays its default.
    let headline = inputs[2].slot.as_ref().unwrap();
    assert_eq!(headline.placeholder.as_deref(), Some("BRUSHWORK"));
    assert_eq!(inputs[2].unknown.get("default"), Some(&json!("BRUSHWORK")));
    assert!(inputs[0].slot.as_ref().unwrap().placeholder.is_none());
    assert_eq!(riso.param("screenCell").unwrap().press, Some(PressPolicy::sweet_range(3.5, 9.0)));
    assert_eq!(riso.param("seed").unwrap().press, Some(PressPolicy::new(PressKind::Rollable)));
    assert_eq!(riso.param("useMask").unwrap().press, Some(PressPolicy::new(PressKind::Fixed)));
    assert_eq!(riso.target(&Backend::Webgl2).unwrap().libs.as_ref().unwrap().len(), 5);
    assert_eq!(riso.layers, None);
}

#[test]
fn looks_upgrade_to_the_modules_ported_from_them() {
    for (look, ported, temporal) in [("tide", "tide-wgsl", Temporal::Continuous), ("poster", "poster", Temporal::Clockless)] {
        let upgraded = upgraded_look(look);
        // Both through the upgrade, so both carry the runtime's defaults.
        let module = upgraded_module(ported);
        assert_eq!(upgraded.schema, MODULE_SCHEMA);
        assert_eq!(upgraded.temporal, temporal, "{look}");
        assert_eq!(upgraded.temporal, module.temporal, "{look}");
        assert_eq!(upgraded.states, module.states, "{look}");
        assert_eq!(upgraded.transitions, module.transitions, "{look}");
        assert_eq!(upgraded.layers, module.layers, "{look}");
        for param in &module.params {
            let mine = upgraded.param(&param.id).unwrap_or_else(|| panic!("{look}: no param {}", param.id));
            assert_eq!(mine.press, param.press, "{look}.{}", param.id);
            assert_eq!(mine.kind, param.kind, "{look}.{}", param.id);
            assert_eq!(mine.default, param.default, "{look}.{}", param.id);
            assert_eq!((mine.min, mine.max), (param.min, param.max), "{look}.{}", param.id);
        }
        for input in upgraded.inputs.as_ref().unwrap() {
            let theirs = module.inputs.as_ref().unwrap().iter().find(|other| other.id == input.id).unwrap();
            assert_eq!((&input.kind, &input.port), (&theirs.kind, &theirs.port), "{look}.{}", input.id);
        }
    }

    let tide = upgraded_look("tide");
    assert_eq!(tide.id, "tide");
    assert_eq!(tide.name, "Tide");
    assert!(tide.description.as_deref().unwrap().starts_with("Bands of colour"));
    assert_eq!(tide.extra.as_ref().unwrap()["sizes"], json!(["4:5"]));
    let metal = tide.target(&Backend::Metal).unwrap();
    assert_eq!(metal.entry.as_deref(), Some("outputs/metal/look.metal"));
    assert_eq!(metal.spices, Some(vec!["hash".to_string(), "noise".to_string(), "color".to_string()]));
    assert_eq!(tide.param("bands").unwrap().help.as_deref(), Some("How many steps the colour takes from top to bottom."));
    assert!(tide.presets.is_empty());
}

#[test]
fn every_example_look_upgrades() {
    for name in common::example_looks() {
        let module = upgraded_look(&name);
        assert_eq!(module.schema, MODULE_SCHEMA, "{name}");
        assert!(!module.targets.is_empty(), "{name}");
        assert!(module.params.iter().all(|param| !param.unknown.contains_key("sweet")), "{name}: a sweet spot was left over");
        let text = upgrade_legacy_module_json(&common::read(&common::examples().join(&name).join("look.json"))).unwrap();
        let wire: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(wire, module_wire_value(&module), "{name}");
        assert_eq!(module_wire_value(&ModuleManifest::from_json(&text).unwrap()), wire, "{name}");
    }
}

#[test]
fn look_upgrades_keep_what_has_no_module_key() {
    let module = upgrade_legacy_module(
        r##"{
      "name": "Riso Dots!",
      "outputs": [{ "kind": "webgpu", "entry": "look.wgsl" }, { "kind": "react", "entry": "Look.tsx" }],
      "dials": [
        { "id": "ink", "type": "color", "default": "#000000", "sweet": ["#000000", 4] },
        { "id": "spread", "type": "number", "default": 0.5, "cost": "rebake" },
        { "id": "mood", "type": "choice", "options": ["a", "b"], "default": "a", "sweet": ["b"] }
      ],
      "inputs": [{ "id": "level", "kind": "number", "min": 0, "max": 2, "optional": true }],
      "layers": [{ "id": "l", "dials": ["spread"], "blend": { "input": "level", "stops": [[0, "s"], ["odd"]] } }],
      "params": "a look key that a module also has",
      "mood": "kept"
    }"##,
    )
    .unwrap();
    assert_eq!(module.id, "riso-dots");
    let backends: Vec<&Backend> = module.targets.iter().map(|target| &target.backend).collect();
    assert_eq!(backends, [&Backend::Wgsl, &Backend::Other("react".into())]);
    // A sweet spot that can't be a press policy stays on the param under its own name, and the param
    // doesn't roll.
    assert_eq!(module.param("ink").unwrap().press, Some(PressPolicy::new(PressKind::Fixed)));
    assert_eq!(module.param("ink").unwrap().unknown.get("sweet"), Some(&json!(["#000000", 4])));
    assert_eq!(module.param("spread").unwrap().cost, Some(ParamCost::Tier(CostTier::Rebake)));
    assert_eq!(module.param("mood").unwrap().press, Some(PressPolicy::sweet_options(vec!["b".into()])));
    let level = &module.inputs.as_ref().unwrap()[0];
    assert_eq!((level.kind.as_deref(), level.port.as_deref(), level.required), (Some("scalar"), Some("signal"), Some(false)));
    assert_eq!(level.unknown.get("max"), Some(&json!(2.0)));
    let stops = &module.layers.as_ref().unwrap()[0].blend.as_ref().unwrap().stops;
    assert_eq!(stops[0].stop(), Some((0.0, "s")));
    assert_eq!(stops[1], BlendStop::Raw(json!(["odd"])));
    assert_eq!(module.extra.as_ref().unwrap()["params"], json!("a look key that a module also has"));
    assert_eq!(module.unknown.get("mood"), Some(&json!("kept")));
}

#[test]
fn other_files_are_refused() {
    let newer = upgrade_legacy_module(r#"{"schema": "render-module/v9", "id": "x"}"#).unwrap_err();
    assert!(matches!(newer, SchemaError::Invalid(_)), "{newer:?}");
    assert!(newer.to_string().contains("render-module/v9"), "{newer}");
    let board = upgrade_legacy_module(r#"{"format": "layerthing.board", "canvases": []}"#).unwrap_err();
    assert!(matches!(board, SchemaError::Invalid(_)), "{board:?}");
    assert!(upgrade_legacy_module("{ nope").is_err());
}

#[test]
fn projects_upgrade_to_the_current_schema() {
    let old = r#"{
      "schema": "render-project/v2",
      "id": "p",
      "title": "Project",
      "canvases": [{
        "id": "c1", "title": "First", "position": [0, 0], "size": [1080, 1350], "output_profile": "web",
        "document": {
          "id": "doc", "nodes": [{ "id": "main", "module": "tide-wgsl", "params": { "bands": 12 } }],
          "output": { "node": "main", "port": "out" }
        }
      }],
      "sequence": { "items": [{ "canvas_id": "c1", "hold_secs": 2, "transition_out": { "duration_secs": 0.5, "mode": "cross_dissolve" } }] },
      "pinned": 9007199254740993
    }"#;
    let project = upgrade_project(old).unwrap();
    assert_eq!(project.schema, RENDER_PROJECT_SCHEMA);
    let document = &project.canvases[0].document;
    assert_eq!(document.schema, RENDER_DOCUMENT_SCHEMA);
    assert_eq!(document.node("main").unwrap().params["bands"], json!(12));
    assert!(document.edges.is_empty() && document.scenes.is_empty());
    assert_eq!(project.unknown["pinned"].as_u64(), Some(9007199254740993));
    let item = &project.sequence.as_ref().unwrap().items[0];
    assert_eq!(item.transition_out.mode, dotwork_schema::SceneTransitionMode::CrossDissolve);

    // Upgrading twice changes nothing, and the JSON form reads back the same.
    let text = upgrade_project_json(old).unwrap();
    assert!(text.contains("9007199254740993"), "{text}");
    assert_eq!(upgrade_project(&text).unwrap(), project);

    // As the old upgrade: a project says render-project/v2, or is a board; nothing else is a project.
    for other in [
        r#"{"schema": "render-project/v1", "id": "p", "title": "P"}"#,
        r#"{"schema": "render-project/v3", "id": "p", "title": "P"}"#,
        r#"{"schema": "render-module/v2", "id": "p", "title": "P"}"#,
        r#"{"id": "p", "title": "P", "canvases": []}"#,
        r#"{"format": "layerthing.look", "name": "x"}"#,
        "[]",
    ] {
        let error = upgrade_project(other).unwrap_err();
        assert_eq!(error, SchemaError::Invalid(UNRECOGNIZED_PROJECT.to_string()), "{other}");
    }
    let missing = upgrade_project(r#"{"schema": "render-project/v2", "id": "p"}"#).unwrap_err();
    assert!(missing.to_string().starts_with("missing \"title\""), "{missing}");
    assert!(upgrade_project_json("{ nope").is_err());
}

#[test]
fn boards_upgrade_to_projects() {
    // The example board, read from its file by what it says.
    let project = upgrade_project_file(&common::examples().join("examples.layerthing")).unwrap();
    assert_eq!((project.schema.as_str(), project.id.as_str(), project.title.as_str()), (RENDER_PROJECT_SCHEMA, "layerthing-board", BOARD_PROJECT_TITLE));
    assert_eq!(project.canvases.len(), 11);
    let roll6 = project.canvases.iter().find(|canvas| canvas.id == "roll6").unwrap();
    assert_eq!(roll6.document.node("main").unwrap().module, "screen");
    assert_eq!(roll6.document.output, PortRef::new("main", "out"));
    assert_eq!((roll6.position, roll6.size), ([3200.0, 1180.0], [1080.0, 1080.0]));
    assert_eq!(roll6.output_profile.as_deref(), Some("metal"));
    assert_eq!(roll6.unknown["locked"], json!(["ink1", "ink2"]));
    assert_eq!(roll6.unknown["dials"]["cell"], json!(24));
    assert_eq!(project.unknown["legacy_format"], json!("layerthing.board"));
    assert!(!project.unknown.contains_key("legacy_version"));
    assert_eq!(project.unknown["pages"][1]["name"], json!("One look, six rolls"));
    assert_eq!(project.viewport.as_ref().unwrap().zoom, 0.25);

    // Any board: its own title, a named canvas, a url canvas, an odd version, and keys this build
    // doesn't know, at every depth, kept exactly.
    let board = r##"{
      "format": "layerthing.board", "version": 0, "title": "Studio Wall",
      "canvases": [
        { "id": "a", "name": "Hero", "look": "looks/tide", "size": [800, 600], "position": [10, 20],
          "spin": { "deg": 9007199254740993 } },
        { "id": "b", "url": "https://example.com", "size": [400, 300], "position": [0, 0] }
      ],
      "viewport": { "center": [1, 2], "zoom": 1.5, "tilt": 3 },
      "palette": ["#fff"]
    }"##;
    let project = upgrade_project(board).unwrap();
    assert_eq!((project.id.as_str(), project.title.as_str()), ("studio-wall", "Studio Wall"));
    assert_eq!(project.unknown["legacy_version"], json!(0));
    assert_eq!(project.unknown["palette"], json!(["#fff"]));
    assert!(!project.unknown.contains_key("title"));
    assert_eq!(project.viewport.as_ref().unwrap().unknown["tilt"], json!(3));
    let hero = &project.canvases[0];
    assert_eq!((hero.title.as_str(), hero.output_profile.as_ref()), ("Hero", None));
    assert_eq!(hero.document.node("main").unwrap().module, "looks/tide");
    assert_eq!(hero.unknown["spin"]["deg"].as_u64(), Some(9007199254740993));
    let frame = &project.canvases[1];
    assert!(frame.document.nodes.is_empty());
    assert_eq!(frame.unknown["url"], json!("https://example.com"));
    // Written and read again, it's a project.
    assert_eq!(upgrade_project(&upgrade_project_json(board).unwrap()).unwrap(), project);

    // A board from a newer LayerThing is refused as the app refuses it.
    let newer = upgrade_project(r#"{"format": "layerthing.board", "version": 2, "canvases": []}"#).unwrap_err();
    assert!(matches!(newer, SchemaError::NewerBoard { .. }), "{newer:?}");
}
