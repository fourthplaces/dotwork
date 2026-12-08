//! Composed skins (docs/skin-dsl-and-springs.md, sections 4.2 and 4.3). `tests/fixtures/poster` has
//! a paint pass of its own and a `kind: "skin"` pass, `finish`, whose sub-skin (`skins/print`)
//! draws two passes: `noise`, at half scale in `rgba16_float` with a spice from the print's own
//! folder, and `press`, which reads the noise and the poster's paint. The print's slot is filled
//! from the paint, its `shift` exposed as `printShift`, its `grain` pinned, and its `ink` role bound
//! to the poster's.
//!
//! - It builds through its folder, through a copy elsewhere, and through a reader of the same files
//!   held in memory under another root, to the same bundle byte for byte; the reader is asked only
//!   for files under that root and the drawer.
//! - The bundle carries no `skin` pass: each print pass is a pass, node and module of its own under
//!   `finish__`, compiled against the print's params from the print's folder and wired to the
//!   paint; only the exposed param and the bound role reach the interface.
//! - It remixes and recompiles without either folder, and an edited print kernel rebakes; a remix
//!   given to the source build is in place before its stages run.
//! - A print at the bake stage (one pass, or mounted there whole) composes, its bake a stage of the
//!   poster's; the print's declared capabilities and runtime class carry into the poster's.
//! - Refs and compositions that don't hold are refused.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use dotwork_compiler::export::{
    bundle_from_module_dir, bundle_from_skin_source, bundle_from_skin_source_with_remix, compile, parse_platforms,
    resolved_param, runner_name, skin_recipe, skin_shader_keys, BuildOptions, Container, ExportError, PackedBundle,
    ReadLimits, Remix, Runners, ShaderSource, ShaderStage, SUB_SKIN_SEPARATOR,
};
use dotwork_runtime::schema::skin::PassKind;
use dotwork_runtime::schema::{CompiledShaderBundle, DotworkBundle, RuntimeClass, SHADERS_RUNNER};
use serde_json::{json, Value};

fn spices() -> PathBuf {
    PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../libs/spices"))
}

fn poster_dir() -> PathBuf {
    PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/poster"))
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

fn wgsl(shader: &CompiledShaderBundle) -> &str {
    shader.targets.wgsl.as_deref().expect("wgsl")
}

/// Checked as it would be written ([`PackedBundle::check`]), and read back the same from either
/// container.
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

/// Every file under `from`, keyed by its path under `to`.
fn files_under(from: &Path, to: &Path, files: &mut BTreeMap<PathBuf, Vec<u8>>) {
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let (path, name) = (entry.path(), to.join(entry.file_name()));
        if path.is_dir() {
            files_under(&path, &name, files);
        } else {
            files.insert(name, std::fs::read(&path).unwrap());
        }
    }
}

/// The poster fixture copied to `to`.
fn copy_poster(to: &Path) {
    let mut files = BTreeMap::new();
    files_under(&poster_dir(), to, &mut files);
    for (path, bytes) in files {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, bytes).unwrap();
    }
}

/// Files held in memory, as a workspace's stores hold them, read by absolute path; every path asked
/// for is recorded.
struct Memory {
    files: BTreeMap<PathBuf, Vec<u8>>,
    asked: RefCell<Vec<PathBuf>>,
}

impl Memory {
    /// The poster fixture under `root`, and the drawer's WGSL spices under `drawer`.
    fn poster(root: &Path, drawer: &Path) -> Memory {
        let mut files = BTreeMap::new();
        files_under(&poster_dir(), root, &mut files);
        files_under(&spices().join("wgsl"), &drawer.join("wgsl"), &mut files);
        Memory { files, asked: RefCell::new(Vec::new()) }
    }

    fn read(&self, path: &Path) -> dotwork_compiler::export::Result<Vec<u8>> {
        self.asked.borrow_mut().push(path.to_path_buf());
        self.files
            .get(path)
            .cloned()
            .ok_or_else(|| ExportError::Io { path: path.to_path_buf(), message: "Not in memory.".to_string() })
    }

    fn build(&self, root: &Path, drawer: &Path, platforms: &str) -> dotwork_compiler::export::Result<PackedBundle> {
        let read = |path: &Path| self.read(path);
        bundle_from_skin_source(root, &read, Some(drawer), &options(platforms), Runners::new()).map(|(packed, _)| packed)
    }

    /// Edits the JSON file at `path`.
    fn edit(&mut self, path: &Path, edit: impl FnOnce(&mut Value)) {
        let mut value: Value = serde_json::from_slice(&self.files[path]).unwrap();
        edit(&mut value);
        self.files.insert(path.to_path_buf(), serde_json::to_vec_pretty(&value).unwrap());
    }
}

#[test]
fn a_composed_skin_builds_the_same_from_its_folder_a_copy_and_a_reader() {
    let folder = build(&poster_dir(), "web,ios,android");
    assert_sound(&folder);

    let root = Path::new("/elsewhere/poster");
    let drawer = Path::new("/elsewhere/spices");
    let memory = Memory::poster(root, drawer);
    let read = memory.build(root, drawer, "web,ios,android").unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(read, folder);
    assert_eq!(read.to_zip().unwrap(), folder.to_zip().unwrap());
    // Only what is under the root and the drawer was asked for: the skins, every kernel, the
    // print's own spice and the drawer's.
    let asked = memory.asked.borrow();
    assert!(asked.iter().all(|path| path.starts_with(root) || path.starts_with(drawer)), "{asked:#?}");
    for file in [
        "skin.json",
        "shaders/paint.wgsl",
        "skins/print/skin.json",
        "skins/print/shaders/noise.wgsl",
        "skins/print/shaders/press.wgsl",
        "skins/print/spices/wgsl/speckle.wgsl",
    ] {
        assert!(asked.contains(&root.join(file)), "{file}: {asked:#?}");
    }
    assert!(asked.contains(&drawer.join("wgsl/hash.wgsl")), "{asked:#?}");

    let copy = tempfile::tempdir().unwrap();
    copy_poster(copy.path());
    assert_eq!(build(copy.path(), "web,ios,android"), folder, "nothing in the bundle names its folder");
}

#[test]
fn a_sub_skin_is_flattened_into_passes_nodes_and_modules_of_its_own() {
    let packed = build(&poster_dir(), "web,ios,android");
    let bundle = &packed.bundle;
    assert_eq!(SUB_SKIN_SEPARATOR, "__");

    // The recipe: no skin pass; the print's passes where `finish` was, wired to the paint.
    let recipe = skin_recipe(bundle).unwrap().unwrap();
    let passes: Vec<&str> = recipe.passes.iter().map(|pass| pass.id.as_str()).collect();
    assert_eq!(passes, ["paint", "finish__noise", "finish__press"]);
    assert!(recipe.passes.iter().all(|pass| pass.kind != PassKind::Skin));
    let edges: Vec<String> = recipe.edges.iter().map(|edge| format!("{} -> {}", edge.from, edge.to)).collect();
    assert_eq!(
        edges,
        ["paint.out -> finish__noise.source", "finish__noise.out -> finish__press.grain", "paint.out -> finish__press.source"]
    );
    assert_eq!(recipe.output.as_deref(), Some("finish__press.out"));
    assert!(recipe.slots.is_empty(), "the print's one slot is filled from the paint");
    assert_eq!(recipe.params.iter().map(|param| param.id.as_str()).collect::<Vec<_>>(), ["ink", "swirl"]);
    // Neither skin declares capabilities, so the recipe doesn't; the bundle says what its passes need.
    assert_eq!(recipe.capabilities, None);
    assert_eq!(bundle.capabilities.clone().expect("capabilities"), json!(["wgsl"]));
    assert_eq!(bundle.runtime_class, RuntimeClass::SandboxedGpu);

    // The document: a node per pass; each print node runs a module of its own, named after it.
    let document = &bundle.skin.document;
    let nodes: Vec<(&str, &str)> = document.nodes.iter().map(|node| (node.id.as_str(), node.module.as_str())).collect();
    assert_eq!(nodes, [("paint", "poster"), ("finish__noise", "finish__noise"), ("finish__press", "finish__press")]);
    assert_eq!(bundle.skin.modules.keys().collect::<Vec<_>>(), ["finish__noise", "finish__press", "poster"]);
    let edges: Vec<String> = document
        .edges
        .iter()
        .map(|edge| format!("{}.{} -> {}.{}", edge.from.node, edge.from.port, edge.to.node, edge.to.port))
        .collect();
    assert_eq!(
        edges,
        ["paint.out -> finish__noise.source", "paint.out -> finish__press.source", "finish__noise.out -> finish__press.grain"]
    );
    assert_eq!((document.output.node.as_str(), document.output.port.as_str()), ("finish__press", "out"));
    assert_eq!(bundle.skin.stages.iter().map(runner_name).collect::<Vec<_>>(), [SHADERS_RUNNER]);

    // Each pass compiles under its node's module, against that module's params: the poster's for
    // the paint, the print's for its passes.
    assert_eq!(skin_shader_keys(bundle).unwrap(), ["poster", "finish__noise", "finish__press"]);
    let (paint_key, paint) = pass_shader(bundle, "paint");
    let (noise_key, noise) = pass_shader(bundle, "finish__noise");
    let (press_key, press) = pass_shader(bundle, "finish__press");
    assert_eq!([paint_key, noise_key, press_key], ["poster", "finish__noise", "finish__press"]);
    assert_eq!(param_ids(paint), ["ink", "swirl"]);
    assert_eq!(param_ids(noise), ["grain", "shift", "ink"]);
    assert_eq!(param_ids(press), ["grain", "shift", "ink"]);
    assert_eq!(
        noise.pass.clone().expect("pass"),
        json!({
            "id": "finish__noise",
            "output": { "id": "out", "format": "rgba16_float", "scale": 0.5, "color_space": "linear" },
            "feedback": false,
        })
    );
    // The paint feeds the noise's `source`; the press samples the noise and the paint.
    assert_eq!(bindings(paint), rows(&[(0, "frame"), (1, "params")]));
    assert_eq!(bindings(noise), rows(&[(0, "frame"), (1, "params"), (6, "source_tex"), (7, "source_samp")]));
    assert_eq!(
        bindings(press),
        rows(&[(0, "frame"), (1, "params"), (6, "grain_tex"), (7, "grain_samp"), (8, "source_tex"), (9, "source_samp")])
    );
    // The noise links lt::hash from the drawer and `speckle` from the print's own folder.
    assert!(wgsl(noise).contains("fn hash_12") && wgsl(noise).contains("fn speckle_at"));
    assert!(wgsl(paint).contains("fn hash_12") && !wgsl(paint).contains("fn speckle_at"));
    assert!(!wgsl(press).contains("fn hash_12"));
    for shader in [paint, noise, press] {
        assert!(shader.targets.metal_msl.is_some() && shader.targets.glsl_es300.is_some() && shader.targets.spirv.is_some());
    }

    // The interface: the poster's params, and of the print's only the exposed one, on the node it
    // reaches first (the print's output), with the print's label and the sweet the poster gives it.
    let interface = &document.interface;
    let params: Vec<(&str, &str, &str)> = interface
        .params
        .iter()
        .map(|param| (param.id.as_str(), param.target.node.as_str(), param.target.param.as_str()))
        .collect();
    assert_eq!(params, [("ink", "paint", "ink"), ("swirl", "paint", "swirl"), ("printShift", "finish__press", "shift")]);
    let shift = interface.params.iter().find(|param| param.id == "printShift").unwrap();
    assert_eq!(shift.label.as_deref(), Some("Shift"));
    assert_eq!(shift.unknown["sweet"], json!([0, 0.01]));
    // The poster's ink role reaches the print's ink on both its nodes.
    assert_eq!(interface.roles.len(), 1);
    let ink: Vec<(&str, &str)> =
        interface.roles[0].targets.iter().map(|target| (target.node.as_str(), target.param.as_str())).collect();
    assert_eq!(interface.roles[0].role, "ink");
    assert_eq!(ink, [("paint", "ink"), ("finish__noise", "ink"), ("finish__press", "ink")]);
    assert!(interface.slots.is_empty());

    // Every print node holds the pin and starts at the poster's ink, over the print's own first scene
    // (still its preset); the poster's scenes carry their ink to the print.
    for node in ["finish__noise", "finish__press"] {
        let found = document.node(node).unwrap();
        assert_eq!(found.preset.as_deref(), Some("clean"), "{node}");
        assert_eq!(resolved_param(bundle, node, "grain"), Some(json!(0.3)), "{node}: pinned");
        assert_eq!(resolved_param(bundle, node, "ink"), Some(json!("#1d2b53")), "{node}: the poster's ink");
        assert_eq!(resolved_param(bundle, node, "shift"), Some(json!(0.006)), "{node}: the print's own default");
    }
    let scenes: Vec<&str> = document.scenes.iter().map(|scene| scene.id.as_str()).collect();
    assert_eq!(scenes, ["dusk", "ember"], "only the poster's scenes");
    let ember = &document.scenes[1].body.params;
    for node in ["paint", "finish__noise", "finish__press"] {
        assert_eq!(ember[node]["ink"], json!("#ff004d"), "{node}");
    }
    assert!(!ember["finish__press"].contains_key("swirl"), "the poster's own params stay on its own node");
    assert_eq!(document.scenes[0].body.params["finish__noise"]["ink"], json!("#1d2b53"));
}

#[test]
fn a_composed_bundle_remixes_and_recompiles_without_its_folders() {
    let packed = build(&poster_dir(), "web,ios,android");
    let read = read_back(&packed, Container::Zip);
    let shaders = shaders_stage(&packed.bundle);

    // The exposed param by its public id, and a scene: config only, nothing rebakes.
    let knob = Remix {
        params: BTreeMap::from([("printShift".to_string(), json!(0.008))]),
        scene: Some("ember".to_string()),
        ..Remix::default()
    };
    let (remixed, report) = compile(&read, &knob, &Runners::new()).unwrap();
    assert!(report.ran.is_empty(), "{report:?}");
    assert_eq!(resolved_param(&remixed.bundle, "finish__press", "shift"), Some(json!(0.008)));
    assert_eq!(resolved_param(&remixed.bundle, "finish__noise", "ink"), Some(json!("#ff004d")));

    // A platform remix recompiles every pass from the bundle's own WGSL: the same text and records.
    let (web, report) = compile(&read, &platforms("web"), &Runners::new()).unwrap();
    assert_eq!(report.ran, [shaders.as_str()]);
    for pass in ["paint", "finish__noise", "finish__press"] {
        let (_, before) = pass_shader(&packed.bundle, pass);
        let (_, after) = pass_shader(&web.bundle, pass);
        assert_eq!(after.targets.wgsl, before.targets.wgsl, "{pass}");
        for record in ["packed_layout", "binding_map"] {
            assert_eq!(after.unknown[record], before.unknown[record], "{pass}: {record}");
        }
        assert_eq!(after.pass, before.pass, "{pass}: pass");
        assert!(after.targets.metal_msl.is_none(), "{pass}");
    }
}

#[test]
fn an_edited_sub_skin_kernel_rebakes_from_the_sub_skins_folder() {
    let copy = tempfile::tempdir().unwrap();
    copy_poster(copy.path());
    let packed = build(copy.path(), "web");
    let print = copy.path().join("skins/print");
    let sources = BTreeMap::from([
        ("poster".to_string(), ShaderSource::Folder(copy.path().to_path_buf())),
        ("finish__noise".to_string(), ShaderSource::Folder(print.clone())),
        ("finish__press".to_string(), ShaderSource::Folder(print.clone())),
    ]);
    let stage = ShaderStage { spices_dir: Some(spices()), sources };
    let runners = Runners::new().with(SHADERS_RUNNER, &stage);
    let (_, report) = compile(&packed, &Remix::default(), &runners).unwrap();
    assert!(report.ran.is_empty(), "the folders' kernels are what the bundle carries: {report:?}");

    let press = print.join("shaders/press.wgsl");
    let text = std::fs::read_to_string(&press).unwrap();
    std::fs::write(&press, text.replace("smoothstep(0.35, 0.65, grain)", "smoothstep(0.3, 0.7, grain)")).unwrap();
    let (edited, report) = compile(&packed, &Remix::default(), &runners).unwrap();
    assert_eq!(report.ran, [shaders_stage(&packed.bundle)]);
    for pass in ["paint", "finish__noise"] {
        assert_eq!(pass_shader(&edited.bundle, pass).1, pass_shader(&packed.bundle, pass).1, "{pass}");
    }
    assert!(wgsl(pass_shader(&edited.bundle, "finish__press").1).contains("smoothstep(0.3, 0.7, grain)"));

    // The print's own spice is part of what its noise compiles from.
    let speckle = print.join("spices/wgsl/speckle.wgsl");
    let text = std::fs::read_to_string(&speckle).unwrap();
    std::fs::write(&speckle, text.replace("43758.5453", "43758.25")).unwrap();
    let (spiced, report) = compile(&edited, &Remix::default(), &runners).unwrap();
    assert_eq!(report.ran, [shaders_stage(&packed.bundle)]);
    assert!(wgsl(pass_shader(&spiced.bundle, "finish__noise").1).contains("43758.25"));
}

/// The poster in memory with `poster` and `print` applied to the two `skin.json`s, built for the web.
fn edited(poster: impl FnOnce(&mut Value), print: impl FnOnce(&mut Value)) -> dotwork_compiler::export::Result<PackedBundle> {
    let (root, drawer) = (Path::new("/memory/poster"), Path::new("/memory/spices"));
    let mut memory = Memory::poster(root, drawer);
    memory.edit(&root.join("skin.json"), poster);
    memory.edit(&root.join("skins/print/skin.json"), print);
    memory.build(root, drawer, "web")
}

/// What refuses the edited poster.
fn refusal(poster: impl FnOnce(&mut Value), print: impl FnOnce(&mut Value)) -> String {
    match edited(poster, print) {
        Ok(_) => panic!("the composition built"),
        Err(error) => error.to_string(),
    }
}

fn same(_: &mut Value) {}

/// The poster with a `photo` slot of its own filling the print's source (its paint then feeds
/// nothing), so a print stage may read it.
fn photo(poster: &mut Value) {
    poster["slots"] = json!([{ "id": "photo", "label": "Photo", "kind": "image" }]);
    poster["passes"][1]["slots"]["source"] = json!("photo");
}

#[test]
fn a_staged_sub_skin_composes_its_stages_into_the_skins() {
    // The print's noise at the bake stage, and the whole print mounted at it: either composes, the
    // noise's bake a stage of the poster's (`finish__noise`, after the shaders), which then needs
    // the runner its pass names, as any bake does.
    let staged = [
        edited(photo, |print| print["passes"][0]["stage"] = json!("bake")),
        edited(
            |poster| {
                photo(poster);
                poster["passes"][1]["stage"] = json!("bake");
            },
            same,
        ),
    ];
    for result in staged {
        match result {
            Err(ExportError::NoRunner { stage }) => assert_eq!(stage, "finish__noise"),
            other => panic!("expected the bake to need its runner: {other:?}"),
        }
    }
}

#[test]
fn a_sub_skins_capabilities_and_runtime_class_carry_into_the_skin() {
    // Declared by the print alone: the flattened recipe and the bundle say them.
    let packed = edited(same, |print| print["capabilities"] = json!(["wgsl", "brushwork-js"])).unwrap();
    let recipe = skin_recipe(&packed.bundle).unwrap().unwrap();
    let carried: Vec<&str> = recipe.capabilities.iter().flatten().map(|capability| capability.as_str()).collect();
    assert_eq!(carried, ["wgsl", "brushwork-js"]);
    assert_eq!(packed.bundle.capabilities.clone().expect("capabilities"), json!(["wgsl", "brushwork-js"]));

    // A brushwork print in a poster that declares no class makes the poster brushwork, and its recipe
    // says so (its own passes alone would be sandboxed-gpu).
    let packed = edited(
        |poster| {
            poster.as_object_mut().unwrap().remove("runtimeClass");
        },
        |print| print["runtimeClass"] = json!("brushwork"),
    )
    .unwrap();
    assert_eq!(packed.bundle.runtime_class, RuntimeClass::Brushwork);
    assert_eq!(skin_recipe(&packed.bundle).unwrap().unwrap().runtime_class, Some(RuntimeClass::Brushwork));
}

#[test]
fn a_source_build_takes_its_remix_before_its_stages_run() {
    let (root, drawer) = (Path::new("/memory/poster"), Path::new("/memory/spices"));
    let memory = Memory::poster(root, drawer);
    let read = |path: &Path| memory.read(path);
    let knob = Remix {
        params: BTreeMap::from([("printShift".to_string(), json!(0.008))]),
        scene: Some("ember".to_string()),
        ..platforms("web")
    };
    let (packed, report) =
        bundle_from_skin_source_with_remix(root, &read, Some(drawer), &options("web,ios,android"), &knob, Runners::new())
            .unwrap();
    // One compile: the shaders ran once, for the remix's platforms, with the config remixed.
    assert_eq!(report.ran, [shaders_stage(&packed.bundle)]);
    assert!(packed.bundle.baked.shaders.values().all(|shader| shader.targets.metal_msl.is_none()));
    assert_eq!(packed.bundle.config.scene.as_deref(), Some("ember"));
    assert_eq!(resolved_param(&packed.bundle, "finish__press", "shift"), Some(json!(0.008)));
    assert_sound(&packed);
    // The config a remix after the build would give.
    let (later, _) = compile(&build(&poster_dir(), "web,ios,android"), &knob, &Runners::new()).unwrap();
    assert_eq!(packed.bundle.config, later.bundle.config);
}

#[test]
fn sub_skins_that_dont_hold_are_refused() {
    let cases: Vec<(String, &str)> = vec![
        (refusal(|poster| poster["passes"][1]["ref"] = json!("../print"), same), "isn't a folder inside the skin's"),
        (refusal(|poster| poster["passes"][1]["ref"] = json!("/memory/poster/skins/print"), same), "isn't a folder inside"),
        (refusal(|poster| poster["passes"][1]["ref"] = json!("print.dotwork"), same), "a .dotwork"),
        (refusal(|poster| poster["passes"][1]["ref"] = json!("skins/none"), same), "skins/none/skin.json"),
        (refusal(same, |print| print["id"] = json!("poster")), "Sub-skins come back round: poster → poster."),
        (refusal(|poster| poster["passes"][1]["pin"] = json!({ "halftone": "round" }), same), "pins \"halftone\""),
        (refusal(|poster| poster["passes"][1]["expose"] = json!({ "misregister": "drift" }), same), "exposes \"misregister\""),
        (refusal(|poster| poster["passes"][1]["slots"]["overlay"] = json!("paint.out"), same), "fills slot \"overlay\""),
        (refusal(|poster| poster["passes"][1]["roles"] = json!({ "paper": "$root.ink" }), same), "binds role \"paper\""),
        // A print bake fed by the poster's live paint: the flattened DAG's stage order doesn't hold.
        (
            refusal(same, |print| print["passes"][0]["stage"] = json!("bake")),
            "poster, its sub-skins flattened: Pass \"finish__noise\" (bake) reads pass \"paint\" (live)",
        ),
        // Mounted at prepare, the print's wgsl passes would run where no wgsl pass does.
        (
            refusal(
                |poster| {
                    photo(poster);
                    poster["passes"][1]["stage"] = json!("prepare");
                },
                same,
            ),
            "skins/print (mounted at the prepare stage): Pass \"noise\"",
        ),
        // A brushwork print inlined into a declared sandboxed-gpu poster would lose its runtime.
        (
            refusal(same, |print| print["runtimeClass"] = json!("brushwork")),
            "Pass \"finish\" (skins/print) is a brushwork sub-skin, which a sandboxed-gpu skin can't run",
        ),
        (refusal(same, |print| print["params"][0]["min"] = json!(2)), "skins/print: Param \"grain\""),
        (
            refusal(
                |poster| {
                    let mut taken = poster["passes"][0].clone();
                    taken["id"] = json!("finish__press");
                    poster["passes"].as_array_mut().unwrap().push(taken);
                },
                same,
            ),
            "twice",
        ),
    ];
    for (error, expected) in cases {
        assert!(error.contains(expected), "expected \"{expected}\" in: {error}");
    }
}
