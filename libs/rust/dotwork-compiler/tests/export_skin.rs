//! Canonical packages: a folder's authored `skin.json` (`dotwork.skin/v1`) built into a `.dotwork`.
//!
//! - Currents (`libs/render-host/assets/modules/currents-wgsl`) builds from its skin and its kernel
//!   through the ordinary loader and through the render host's paired call alike, with the full
//!   recipe, its literal scene ids, and a shader carrying the 48-byte frame, the packed layout, the
//!   binding map and its pass's output; it writes, reads back, remixes without its folder and
//!   recompiles from its own WGSL byte for byte.
//! - `tests/fixtures/trails` is a real multi-pass skin: a feedback simulation at half scale in
//!   `rgba16_float`, and a finish that reads it through an edge. Each pass compiles against its own
//!   layout (`prev` for the feedback, `source` for the edge), the stage's input hash follows only
//!   what the compile reads, an edited kernel rebakes, and what another tool added to a baked shader
//!   survives a recompile.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use dotwork_compiler::export::{
    bundle_from_module_dir, compile, content_hash, parse_platforms, render_host_module, runner_name, skin_recipe,
    skin_shader_keys, stage_input_hash, BuildOptions, Container, ExportError, PackedBundle, ReadLimits, Remix, Runners,
    ShaderSource, ShaderStage,
};
use dotwork_runtime::schema::skin::Skin as CanonicalSkin;
use dotwork_runtime::schema::{
    CompiledShaderBundle, DotworkBundle, ModuleManifest, ParamType, RuntimeClass, SpirvTarget, ANDROID_GLSL_PRECISION,
    SHADERS_RUNNER,
};
use serde_json::{json, Value};

fn repo() -> PathBuf {
    PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../.."))
}

fn spices() -> PathBuf {
    repo().join("libs/spices")
}

fn render_host_assets() -> PathBuf {
    repo().join("libs/render-host/assets")
}

fn currents_dir() -> PathBuf {
    render_host_assets().join("modules/currents-wgsl")
}

fn trails_dir() -> PathBuf {
    PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/trails"))
}

fn options(platforms: &str) -> BuildOptions {
    BuildOptions { platforms: parse_platforms(platforms).unwrap(), ..BuildOptions::default() }
}

fn build(dir: &Path, platforms: &str) -> PackedBundle {
    bundle_from_module_dir(dir, Some(&spices()), &options(platforms), Runners::new())
        .unwrap_or_else(|error| panic!("{}: {error}", dir.display()))
        .0
}

fn platforms(list: &str) -> Remix {
    Remix { platforms: Some(parse_platforms(list).unwrap()), ..Remix::default() }
}

/// The id of the stage the built-in shader runner runs.
fn shaders_stage(bundle: &DotworkBundle) -> String {
    bundle.skin.stages.iter().find(|stage| runner_name(stage) == SHADERS_RUNNER).expect("a shaders stage").id.clone()
}

/// The baked shader of a recipe pass, found by the pass id its record names, with its key.
fn pass_shader<'b>(bundle: &'b DotworkBundle, pass: &str) -> (&'b String, &'b CompiledShaderBundle) {
    bundle
        .baked
        .shaders
        .iter()
        .find(|(_, shader)| shader.pass.as_ref().is_some_and(|record| record["id"] == pass))
        .unwrap_or_else(|| panic!("no baked shader for pass \"{pass}\""))
}

/// `(binding, name)` of each entry of a shader's binding map.
fn bindings(shader: &CompiledShaderBundle) -> Vec<(u64, String)> {
    shader.unknown["binding_map"]
        .as_array()
        .expect("a binding map")
        .iter()
        .map(|binding| (binding["binding"].as_u64().unwrap(), binding["name"].as_str().unwrap().to_string()))
        .collect()
}

fn rows(list: &[(u64, &str)]) -> Vec<(u64, String)> {
    list.iter().map(|(binding, name)| (*binding, name.to_string())).collect()
}

fn param_ids(shader: &CompiledShaderBundle) -> Vec<String> {
    shader.unknown["packed_layout"]["params"]
        .as_array()
        .expect("a packed layout")
        .iter()
        .map(|param| param["param"].as_str().unwrap().to_string())
        .collect()
}

/// A package as it would be written: in memory the asset bytes sit beside the bundle until it is
/// sealed, so the check is [`PackedBundle::check`] (the sealed manifest's problems, its `skinHash`,
/// each asset's bytes against its record) and the manifest each container persists, read back.
fn assert_sound(packed: &PackedBundle) {
    packed.check().unwrap_or_else(|error| panic!("{error}"));
    for container in [Container::Zip, Container::Json] {
        let sealed = packed.sealed(container).unwrap();
        assert_eq!(sealed.problems(), Vec::<String>::new(), "{container:?}");
        assert_eq!(read_back(packed, container), *packed, "{container:?}");
    }
}

fn read_back(packed: &PackedBundle, container: Container) -> PackedBundle {
    PackedBundle::from_bytes(&packed.to_bytes(container).unwrap(), None, ReadLimits::default()).unwrap()
}

/// The trails fixture copied where a test may edit it.
fn trails_copy() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("shaders")).unwrap();
    for file in ["skin.json", "shaders/sim.wgsl", "shaders/finish.wgsl"] {
        std::fs::copy(trails_dir().join(file), dir.path().join(file)).unwrap();
    }
    dir
}

#[test]
fn currents_builds_its_authored_skin_through_either_loader() {
    let ordinary = build(&currents_dir(), "web,ios,android");
    // The render host's paired call names the module's old compiled WGSL; the skin still wins.
    let (module_dir, compiled) = render_host_module(&render_host_assets(), "currents-wgsl").unwrap();
    let paired_options = BuildOptions { compiled_wgsl: Some(compiled.clone()), ..options("web,ios,android") };
    let (paired, _) = bundle_from_module_dir(&module_dir, Some(&spices()), &paired_options, Runners::new()).unwrap();

    let raw = std::fs::read_to_string(currents_dir().join("skin.json")).unwrap();
    let authored = CanonicalSkin::from_json(&raw).unwrap();
    for packed in [&ordinary, &paired] {
        assert_eq!(skin_recipe(&packed.bundle).unwrap().as_ref(), Some(&authored), "the full canonical recipe");
    }
    assert_eq!(ordinary.bundle.skin.recipe.as_ref().expect("recipe"), paired.bundle.skin.recipe.as_ref().expect("recipe"));
    // Byte for byte the same shader (and SPIR-V asset), and so the same bundle.
    assert_eq!(ordinary.bundle.baked.shaders, paired.bundle.baked.shaders);
    assert_eq!(ordinary.assets, paired.assets);
    assert_eq!(ordinary, paired);
    assert_eq!(ordinary.to_zip().unwrap(), paired.to_zip().unwrap());

    let (_, shader) = pass_shader(&ordinary.bundle, "main");
    assert_eq!(shader.unknown["frame_layout"]["layout"], "canonical");
    assert_eq!(shader.unknown["frame_layout"]["size"], 48);
    let wgsl = shader.targets.wgsl.as_deref().unwrap();
    let kernel = std::fs::read_to_string(currents_dir().join("shaders/currents.wgsl")).unwrap();
    assert!(wgsl.starts_with("// Generated by dotwork-shader") && wgsl.contains(&kernel), "the authored kernel");
    let old = std::fs::read_to_string(compiled).unwrap();
    assert_ne!(wgsl.trim_end(), old.trim_end(), "not the old compiled shader");
}

#[test]
fn currents_compiles_writes_reads_and_remixes_as_a_package() {
    let packed = build(&currents_dir(), "web,ios,android");
    let bundle = &packed.bundle;
    assert_eq!(bundle.runtime_class, RuntimeClass::SandboxedGpu);
    assert_eq!(bundle.capabilities.clone().expect("capabilities"), json!(["wgsl"]), "what its one wgsl pass needs");
    assert_sound(&packed);

    // The recipe's own id and scene ids, literally, in the recipe and in the package's document.
    let recipe = skin_recipe(bundle).unwrap().unwrap();
    assert_eq!(recipe.id, "currents");
    let scenes = ["currents-classic", "cyan-wake", "amber-dusk"];
    assert_eq!(recipe.scenes.iter().map(|scene| scene.id.as_str()).collect::<Vec<_>>(), scenes);
    for id in scenes {
        assert!(bundle.skin.document.scenes.iter().any(|scene| scene.id == id), "scene {id}");
    }

    // One drawing pass: the lowered package runs it as node `main` of module `currents` (the skin's
    // id), and its shader is that module's. The public params sit on that node by their own ids.
    let keys = skin_shader_keys(bundle).unwrap();
    let (key, shader) = pass_shader(bundle, "main");
    assert_eq!(key, "currents");
    assert_eq!(keys, [key.as_str()]);
    assert_eq!(bundle.skin.modules.keys().collect::<Vec<_>>(), ["currents"]);
    let node = bundle.skin.document.node("main").expect("node main");
    assert_eq!(node.module, "currents");
    let wake = bundle.skin.document.interface.params.iter().find(|param| param.id == "wake").expect("public wake");
    assert_eq!((wake.target.node.as_str(), wake.target.param.as_str()), ("main", "wake"));
    assert_eq!(
        shader.pass.clone().expect("pass"),
        json!({
            "id": "main",
            "output": { "id": "out", "format": "rgba8_unorm", "scale": 1.0, "color_space": "srgb" },
            "feedback": false,
        })
    );
    // The packed layout is the skin's 31 params in order, hidden `stir` included; Currents binds
    // only the frame and the params.
    let ids: Vec<String> = recipe.params.iter().map(|param| param.id.clone()).collect();
    assert_eq!(param_ids(shader), ids);
    assert_eq!(ids.len(), 31);
    assert_eq!(shader.unknown["packed_layout"]["packing"], "std140");
    assert_eq!(bindings(shader), rows(&[(0, "frame"), (1, "params")]));
    let targets = &shader.targets;
    assert!(targets.wgsl.is_some() && targets.metal_msl.is_some(), "web and ios");
    let glsl = targets.glsl_es300.as_deref().unwrap();
    for line in ANDROID_GLSL_PRECISION {
        assert!(glsl.contains(line), "{line}");
    }
    let Some(SpirvTarget::Asset(spirv)) = &targets.spirv else { panic!("{:?}", targets.spirv) };
    assert!(packed.assets.contains_key(&spirv.asset));
    let receipt = bundle.receipt.as_ref().unwrap();
    assert_eq!(receipt.shader_hashes[key]["wgsl"], content_hash(targets.wgsl.as_deref().unwrap().as_bytes()));

    // Written and read back in either container, the same bundle and the same bytes again.
    for container in [Container::Zip, Container::Json] {
        let bytes = packed.to_bytes(container).unwrap();
        let read = PackedBundle::from_bytes(&bytes, None, ReadLimits::default()).unwrap();
        assert_eq!(read, packed, "{container:?}");
        assert_eq!(read.to_bytes(container).unwrap(), bytes, "{container:?}");
    }

    // Remixed without its folder: a public param and a scene by their authored ids rebake nothing.
    let read = read_back(&packed, Container::Zip);
    let shaders = shaders_stage(bundle);
    let knob = Remix {
        params: BTreeMap::from([("wake".to_string(), json!(0.21))]),
        scene: Some("cyan-wake".to_string()),
        ..Remix::default()
    };
    let (remixed, report) = compile(&read, &knob, &Runners::new()).unwrap();
    assert!(report.ran.is_empty(), "{report:?}");
    assert!(report.kept.contains(&shaders));
    assert_eq!(remixed.bundle.config.scene.as_deref(), Some("cyan-wake"));
    assert_eq!(remixed.bundle.baked.shaders, bundle.baked.shaders);
    assert_eq!(remixed.bundle.skin.recipe.as_ref().expect("recipe"), bundle.skin.recipe.as_ref().expect("recipe"));

    // A platform remix recompiles from the bundle's own WGSL: the same text, layouts and pass.
    let (web, report) = compile(&remixed, &platforms("web"), &Runners::new()).unwrap();
    assert_eq!(report.ran, [shaders.as_str()]);
    let (_, after) = pass_shader(&web.bundle, "main");
    assert_eq!(after.targets.wgsl, shader.targets.wgsl);
    assert_eq!(after.targets.glsl_es300, shader.targets.glsl_es300);
    assert!(after.targets.metal_msl.is_none() && after.targets.spirv.is_none());
    for record in ["frame_layout", "packed_layout", "binding_map"] {
        assert_eq!(after.unknown[record], shader.unknown[record], "{record}");
    }
    assert_eq!(after.pass, shader.pass, "pass");
    // And back to every platform: the build's shader again, then current.
    let (all, report) = compile(&web, &platforms("web,ios,android"), &Runners::new()).unwrap();
    assert_eq!(report.ran, [shaders.as_str()]);
    assert_eq!(pass_shader(&all.bundle, "main").1, shader);
    let (_, report) = compile(&all, &Remix::default(), &Runners::new()).unwrap();
    assert!(report.ran.is_empty() && report.kept.contains(&shaders), "{report:?}");
}

#[test]
fn a_multi_pass_skin_compiles_each_pass_against_its_own_feedback_and_edges() {
    let packed = build(&trails_dir(), "web,ios,android");
    let bundle = &packed.bundle;
    assert_sound(&packed);
    // Two drawing passes: the lowered package has a node and a module per pass, each named after it,
    // joined by the recipe's edge, and each module's shader is its pass's.
    let (sim_key, sim) = pass_shader(bundle, "sim");
    let (finish_key, finish) = pass_shader(bundle, "finish");
    assert_eq!((sim_key.as_str(), finish_key.as_str()), ("sim", "finish"));
    assert_eq!(skin_shader_keys(bundle).unwrap(), ["sim", "finish"], "in pass order");
    assert_eq!(bundle.skin.modules.keys().collect::<Vec<_>>(), ["finish", "sim"]);
    for pass in ["sim", "finish"] {
        assert_eq!(bundle.skin.document.node(pass).expect("a node per pass").module, pass);
    }
    let edges: Vec<String> = bundle
        .skin
        .document
        .edges
        .iter()
        .map(|edge| format!("{}.{} -> {}.{}", edge.from.node, edge.from.port, edge.to.node, edge.to.port))
        .collect();
    assert_eq!(edges, ["sim.out -> finish.source"]);

    assert_eq!(
        sim.pass.clone().expect("pass"),
        json!({
            "id": "sim",
            "output": { "id": "out", "format": "rgba16_float", "scale": 0.5, "color_space": "linear" },
            "feedback": true,
        })
    );
    assert_eq!(
        finish.pass.clone().expect("pass"),
        json!({
            "id": "finish",
            "output": { "id": "out", "format": "rgba8_unorm", "scale": 1.0, "color_space": "srgb" },
            "feedback": false,
        })
    );

    // The feedback pass binds its last frame as `prev`; the finish binds the edge's `source`. Either
    // takes the slot after the image's and the mask's (bindings 6 and 7).
    assert_eq!(bindings(sim), rows(&[(0, "frame"), (1, "params"), (6, "prev_tex"), (7, "prev_samp")]));
    assert_eq!(bindings(finish), rows(&[(0, "frame"), (1, "params"), (6, "source_tex"), (7, "source_samp")]));
    for (shader, input) in [(sim, "prev"), (finish, "source")] {
        let map = shader.unknown["binding_map"].as_array().unwrap();
        assert!(map.iter().all(|binding| binding["declared"] == true), "{input}: every binding is in the shader");
        assert_eq!(map[2]["input"], input);
        assert_eq!(shader.unknown["frame_layout"]["size"], 48, "{input}");
    }
    // Both pack the skin's params, hidden `spark` included, the same way.
    assert_eq!(param_ids(sim), ["decay", "tint", "spark"]);
    assert_eq!(sim.unknown["packed_layout"], finish.unknown["packed_layout"]);
    // Only the simulation uses lt::hash.
    assert!(sim.targets.wgsl.as_deref().unwrap().contains("fn hash_12"));
    assert!(!finish.targets.wgsl.as_deref().unwrap().contains("fn hash_12"));
    for shader in [sim, finish] {
        assert!(shader.targets.metal_msl.is_some() && shader.targets.glsl_es300.is_some());
        assert!(matches!(shader.targets.spirv, Some(SpirvTarget::Asset(_))));
    }

    // Written, read, remixed and recompiled without the folder.
    let read = read_back(&packed, Container::Zip);
    assert_eq!(read, packed);
    let shaders = shaders_stage(bundle);
    let knob = Remix { params: BTreeMap::from([("decay".to_string(), json!(0.95))]), ..Remix::default() };
    let (_, report) = compile(&read, &knob, &Runners::new()).unwrap();
    assert!(report.ran.is_empty(), "{report:?}");
    let (web, report) = compile(&read, &platforms("web"), &Runners::new()).unwrap();
    assert_eq!(report.ran, [shaders.as_str()]);
    for (pass, before) in [("sim", sim), ("finish", finish)] {
        let (_, after) = pass_shader(&web.bundle, pass);
        assert_eq!(after.targets.wgsl, before.targets.wgsl, "{pass}");
        assert_eq!(after.unknown["binding_map"], before.unknown["binding_map"], "{pass}");
        assert_eq!(after.pass.clone().expect("pass"), before.pass.clone().expect("pass"), "{pass}");
    }
}

#[test]
fn an_edited_kernel_rebakes_and_an_unchanged_folder_keeps() {
    let dir = trails_copy();
    let packed = build(dir.path(), "web");
    let shaders = shaders_stage(&packed.bundle);
    let sources: BTreeMap<String, ShaderSource> = skin_shader_keys(&packed.bundle)
        .unwrap()
        .into_iter()
        .map(|key| (key, ShaderSource::Folder(dir.path().to_path_buf())))
        .collect();
    let stage = ShaderStage { spices_dir: Some(spices()), sources };
    let runners = Runners::new().with(SHADERS_RUNNER, &stage);
    let (_, report) = compile(&packed, &Remix::default(), &runners).unwrap();
    assert!(report.ran.is_empty(), "the folder's kernels are what the bundle carries: {report:?}");

    let finish = dir.path().join("shaders/finish.wgsl");
    let text = std::fs::read_to_string(&finish).unwrap();
    std::fs::write(finish, text.replace("mix(1.0, 0.85, frame.calm)", "mix(1.0, 0.8, frame.calm)")).unwrap();
    let (edited, report) = compile(&packed, &Remix::default(), &runners).unwrap();
    assert_eq!(report.ran, [shaders]);
    assert_eq!(pass_shader(&edited.bundle, "sim").1, pass_shader(&packed.bundle, "sim").1);
    let wgsl = pass_shader(&edited.bundle, "finish").1.targets.wgsl.clone().unwrap();
    assert!(wgsl.contains("mix(1.0, 0.8, frame.calm)"), "{wgsl}");
}

#[test]
fn the_shader_stage_input_follows_only_what_the_passes_compile_from() {
    let packed = build(&trails_dir(), "web");
    let bundle = &packed.bundle;
    let stage = bundle.skin.stages.iter().find(|stage| runner_name(stage) == SHADERS_RUNNER).unwrap();
    let none = BTreeMap::new();
    let base = stage_input_hash(bundle, stage, &none);
    let with = |edit: fn(&mut Value)| {
        let mut bundle = bundle.clone();
        edit(bundle.skin.recipe.as_mut().unwrap());
        stage_input_hash(&bundle, stage, &none)
    };
    // Labels, sweet spots and scenes aren't something a shader reads.
    assert_eq!(with(|recipe| recipe["params"][0]["label"] = json!("Fade")), base);
    assert_eq!(with(|recipe| recipe["params"][0]["sweet"] = json!([0.8, 0.9])), base);
    assert_eq!(with(|recipe| recipe["scenes"][0]["label"] = json!("Embers")), base);
    // Feedback, libs, entries, edges and outputs are.
    let edits: [fn(&mut Value); 5] = [
        |recipe| recipe["passes"][0]["feedback"] = json!(false),
        |recipe| recipe["passes"][0]["uses"] = json!([]),
        |recipe| recipe["passes"][1]["entry"] = json!("shaders/other.wgsl"),
        |recipe| recipe["edges"][0]["to"] = json!("finish.glow"),
        |recipe| recipe["passes"][0]["output"]["format"] = json!("rgba8_unorm"),
    ];
    for (index, edit) in edits.into_iter().enumerate() {
        assert_ne!(with(edit), base, "edit {index}");
    }
    // So is the params' layout, which a pass compiles from the module it runs as.
    let module_edits: [fn(&mut ModuleManifest); 2] = [
        |module| module.params[2].hidden = Some(false),
        |module| module.params[1].kind = ParamType::Number,
    ];
    for (index, edit) in module_edits.into_iter().enumerate() {
        let mut edited = bundle.clone();
        edit(edited.skin.modules.get_mut("sim").unwrap());
        assert_ne!(stage_input_hash(&edited, stage, &none), base, "module edit {index}");
    }
}

#[test]
fn what_another_tool_added_to_a_baked_shader_survives_a_recompile() {
    let mut packed = build(&trails_dir(), "web");
    let key = pass_shader(&packed.bundle, "finish").0.clone();
    let note = json!({ "by": "another tool", "lut": "warm" });
    packed.bundle.baked.shaders.get_mut(&key).unwrap().unknown.insert("grade".to_string(), note.clone());
    let read = read_back(&packed, Container::Json);
    let (recompiled, report) = compile(&read, &platforms("web,ios"), &Runners::new()).unwrap();
    assert_eq!(report.ran, [shaders_stage(&packed.bundle)]);
    let (_, shader) = pass_shader(&recompiled.bundle, "finish");
    assert_eq!(shader.unknown["grade"], note);
    assert!(shader.targets.metal_msl.is_some(), "this compile's targets");
    assert_eq!(shader.pass.clone().expect("pass")["id"], "finish");
}

#[test]
fn a_skin_that_doesnt_hold_is_refused_never_passed_over() {
    // A folder with a module that builds, beside a skin with a problem: the skin is what's built,
    // so the build fails rather than quietly exporting the module.
    let dir = tempfile::tempdir().unwrap();
    let glow = PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/glow"));
    for file in ["module.json", "shader.wgsl"] {
        std::fs::copy(glow.join(file), dir.path().join(file)).unwrap();
    }
    let raw = std::fs::read_to_string(trails_dir().join("skin.json")).unwrap();
    let mut skin: Value = serde_json::from_str(&raw).unwrap();
    skin["passes"][1].as_object_mut().unwrap().remove("entry");
    std::fs::write(dir.path().join("skin.json"), serde_json::to_string_pretty(&skin).unwrap()).unwrap();
    let error = bundle_from_module_dir(dir.path(), Some(&spices()), &options("web"), Runners::new()).unwrap_err();
    assert!(
        matches!(&error, ExportError::Bundle(problems) if problems.iter().any(|problem| problem.contains("no entry file"))),
        "{error:?}"
    );

    // A skin that doesn't read strictly is refused too.
    skin["passes"][1]["entry"] = json!("shaders/finish.wgsl");
    skin["flavour"] = json!("unknown key");
    std::fs::write(dir.path().join("skin.json"), serde_json::to_string_pretty(&skin).unwrap()).unwrap();
    assert!(bundle_from_module_dir(dir.path(), Some(&spices()), &options("web"), Runners::new()).is_err());

    // With the skin gone the folder is a module again.
    std::fs::remove_file(dir.path().join("skin.json")).unwrap();
    let (packed, _) = bundle_from_module_dir(dir.path(), Some(&spices()), &options("web"), Runners::new()).unwrap();
    assert!(packed.bundle.skin.recipe.is_none());
}
