//! Sub-skins with `prepare` and `bake` stages, built through `bundle_from_skin_source` and remixed
//! with `compile` (docs/skin-dsl-and-springs.md, sections 4.1 to 4.3): the mounted sub-skin's stages
//! are namespaced under its skin pass and keep their runners, the shader compile stays one stage,
//! dependencies cross the mount both ways (a skin stage feeding a sub-skin stage, a skin slot feeding
//! one, a slot the sub-skin promotes, one sub-skin's bake feeding a sibling's stage in either
//! authored order), each new slot input or param re-runs exactly the stages that read it, and a build
//! given a remix (`bundle_from_skin_source_with_remix`) hands its first runs the remixed inputs.
//!
//! Every skin here is read from memory through the reader, at absolute paths under its root; runners
//! are stand-ins that record the stages they are handed.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use dotwork_compiler::export::{
    bundle_from_skin_source, bundle_from_skin_source_with_remix, compile, runner_name, BuildOptions, ExportError,
    PackedBundle, Remix, Runners, SlotFill, StageOutput, StageRunner,
};
use dotwork_runtime::schema::{CostTier, ParamTarget, SkinConfig, StageSpec, SHADERS_RUNNER};
use serde_json::{json, Value};

/// A skin folder in memory: absolute path to bytes.
struct Files(BTreeMap<PathBuf, Vec<u8>>);

impl Files {
    fn new(root: &str, files: &[(&str, String)]) -> Files {
        Files(files.iter().map(|(path, text)| (Path::new(root).join(path), text.clone().into_bytes())).collect())
    }

    fn read(&self, path: &Path) -> dotwork_compiler::export::Result<Vec<u8>> {
        self.0.get(path).cloned().ok_or_else(|| ExportError::Io {
            path: path.to_path_buf(),
            message: "not a file of this test's skin".to_string(),
        })
    }
}

/// A stand-in for a prepare or bake runner: it records every stage it runs, as the compile hands it,
/// with the config the bundle had then.
struct Recorder {
    name: &'static str,
    runs: RefCell<Vec<(StageSpec, SkinConfig)>>,
}

impl Recorder {
    fn new(name: &'static str) -> Recorder {
        Recorder { name, runs: RefCell::new(Vec::new()) }
    }

    fn ran(&self) -> Vec<StageSpec> {
        self.runs.borrow().iter().map(|(stage, _)| stage.clone()).collect()
    }

    fn configs(&self) -> Vec<SkinConfig> {
        self.runs.borrow().iter().map(|(_, config)| config.clone()).collect()
    }
}

impl StageRunner for Recorder {
    fn fingerprint(&self, _: &StageSpec, _: &PackedBundle) -> dotwork_compiler::export::Result<Value> {
        Ok(json!({ "runner": self.name }))
    }

    fn run(&self, stage: &StageSpec, packed: &PackedBundle) -> dotwork_compiler::export::Result<StageOutput> {
        self.runs.borrow_mut().push((stage.clone(), packed.bundle.config.clone()));
        Ok(StageOutput::default())
    }
}

fn skin(value: Value) -> String {
    serde_json::to_string_pretty(&value).unwrap()
}

fn sorted(list: &[String]) -> Vec<&str> {
    let mut out: Vec<&str> = list.iter().map(String::as_str).collect();
    out.sort_unstable();
    out
}

fn set(list: &[String]) -> BTreeSet<&str> {
    list.iter().map(String::as_str).collect()
}

/// An image slot's new content: PNG's signature is all the remix checks.
fn picture(seed: u8) -> SlotFill {
    let mut bytes = b"\x89PNG\r\n\x1a\n".to_vec();
    bytes.extend([seed; 24]);
    SlotFill::Asset { mime_type: "image/png".to_string(), bytes }
}

fn with_slot(slot: &str, fill: SlotFill) -> Remix {
    Remix { slots: BTreeMap::from([(slot.to_string(), fill)]), ..Remix::default() }
}

fn with_param(key: &str, value: Value) -> Remix {
    Remix { params: BTreeMap::from([(key.to_string(), value)]), ..Remix::default() }
}

const PRESS: &str = "/press";

/// `press`: an ml pass (`segment`, reading the `photo` slot) feeds the `print` sub-skin mounted as
/// `finish`, which also takes the `stock` slot as its `paper`; `frame` draws what `finish` makes.
/// `print` cuts out its source (ml, prepare), bakes dots from the cutout, its paper and its own
/// unfilled `grainmap` slot at a `bake`-cost `density`, and prints them live.
fn press() -> Files {
    let mut files = vec![
        (
            "skin.json",
            skin(json!({
                "format": "dotwork.skin", "version": 1, "id": "press", "name": "Press",
                "runtimeClass": "sandboxed-gpu",
                "slots": [{ "id": "photo", "kind": "image" }, { "id": "stock", "kind": "image" }],
                "params": [{ "id": "gain", "type": "number", "min": 0, "max": 2, "step": 0.1, "default": 1 }],
                "passes": [
                    { "id": "segment", "stage": "prepare", "kind": "ml", "op": "test/segment" },
                    { "id": "finish", "kind": "skin", "ref": "skins/print", "slots": { "source": "segment.out", "paper": "stock" } },
                    { "id": "frame", "kind": "wgsl", "entry": "shaders/frame.wgsl" }
                ],
                "edges": [
                    { "from": "photo", "to": "segment.source" },
                    { "from": "finish.out", "to": "frame.source" }
                ],
                "output": "frame.out"
            })),
        ),
        (
            "shaders/frame.wgsl",
            kernel("    let art = textureSample(source_tex, source_samp, uv).rgb;\n    return vec4<f32>(art * params.gain, 1.0);"),
        ),
    ];
    files.extend(print_skin());
    Files::new(PRESS, &files)
}

/// A dotwork-shader kernel with this body.
fn kernel(body: &str) -> String {
    format!("fn shade(uv: vec2<f32>) -> vec4<f32> {{\n{body}\n}}\n")
}

/// The `print` sub-skin's files, in `skins/print`.
fn print_skin() -> Vec<(&'static str, String)> {
    vec![
            (
                "skins/print/skin.json",
                skin(json!({
                    "format": "dotwork.skin", "version": 1, "id": "print", "name": "Print",
                    "runtimeClass": "sandboxed-gpu",
                    "slots": [
                        { "id": "source", "kind": "image" },
                        { "id": "paper", "kind": "image" },
                        { "id": "grainmap", "kind": "image" }
                    ],
                    "params": [{ "id": "density", "type": "number", "min": 0, "max": 1, "step": 0.05, "default": 0.5, "cost": "bake" }],
                    "passes": [
                        { "id": "cutout", "stage": "prepare", "kind": "ml", "op": "test/cutout" },
                        { "id": "dots", "stage": "bake", "kind": "wgsl", "entry": "shaders/dots.wgsl" },
                        { "id": "print", "kind": "wgsl", "entry": "shaders/print.wgsl" }
                    ],
                    "edges": [
                        { "from": "source", "to": "cutout.source" },
                        { "from": "cutout.out", "to": "dots.mask" },
                        { "from": "paper", "to": "dots.paper" },
                        { "from": "grainmap", "to": "dots.grain" },
                        { "from": "dots.out", "to": "print.dots" }
                    ],
                    "output": "print.out"
                })),
            ),
            (
                "skins/print/shaders/dots.wgsl",
                kernel("    let cell = fract(uv * 40.0) - vec2<f32>(0.5, 0.5);\n    let ink = select(0.0, 1.0, length(cell) < params.density * 0.5);\n    return vec4<f32>(ink, ink, ink, 1.0);"),
            ),
            (
                "skins/print/shaders/print.wgsl",
                kernel("    let ink = textureSample(dots_tex, dots_samp, uv).r;\n    return vec4<f32>(vec3<f32>(1.0 - ink), 1.0);"),
            ),
    ]
}

/// The runners `press` needs besides the built-in shader compile, each under the name its stage runs by.
struct PressRunners {
    segment: Recorder,
    cutout: Recorder,
    dots: Recorder,
}

impl PressRunners {
    fn new() -> PressRunners {
        PressRunners { segment: Recorder::new("segment-1"), cutout: Recorder::new("cutout-1"), dots: Recorder::new("dots-1") }
    }

    fn runners(&self) -> Runners<'_> {
        Runners::new().with("test/segment", &self.segment).with("test/cutout", &self.cutout).with("dots", &self.dots)
    }
}

#[test]
fn a_mounted_sub_skins_stages_are_namespaced_keep_their_runners_and_share_the_shader_compile() {
    let files = press();
    let read = |path: &Path| files.read(path);
    let rig = PressRunners::new();
    let (packed, report) =
        bundle_from_skin_source(Path::new(PRESS), &read, None, &BuildOptions::default(), rig.runners()).unwrap();
    let stages = &packed.bundle.skin.stages;
    let ids: Vec<String> = stages.iter().map(|stage| stage.id.clone()).collect();
    assert_eq!(sorted(&ids), ["finish__cutout", "finish__dots", "segment", "shaders"]);
    assert_eq!(sorted(&report.ran), sorted(&ids), "a fresh build runs every stage");
    assert_eq!(
        stages.iter().filter(|stage| runner_name(stage) == SHADERS_RUNNER).count(),
        1,
        "the skin's and the sub-skin's WGSL compile in one stage"
    );

    // The skin's ml stage bakes for the sub-skin node its output reaches, through the sub-skin's own
    // ml stage.
    let segment = rig.segment.ran();
    assert_eq!(segment.len(), 1);
    assert_eq!((segment[0].id.as_str(), segment[0].node.as_deref()), ("segment", Some("finish__dots")));
    assert_eq!(segment[0].slots, ["photo"]);

    // The sub-skin's ml stage runs after the skin's stage that fills its source, by its own runner.
    let cutout = rig.cutout.ran();
    assert_eq!(cutout.len(), 1);
    let cutout = &cutout[0];
    assert_eq!((cutout.id.as_str(), cutout.run.as_deref(), cutout.tier.clone()), ("finish__cutout", Some("test/cutout"), CostTier::Prepare));
    assert_eq!(cutout.node.as_deref(), Some("finish__dots"));
    assert_eq!(cutout.after, ["segment"]);
    assert!(cutout.slots.is_empty(), "its source is a stage's output, not a slot: {:?}", cutout.slots);

    // The sub-skin's bake, run by its id as before: after the shared compile and the cutout, reading
    // the skin's slot that fills its paper, the slot it promotes, and its param on its own node.
    let dots = rig.dots.ran();
    assert_eq!(dots.len(), 1);
    let dots = &dots[0];
    assert_eq!((dots.id.as_str(), dots.run.as_deref(), dots.tier.clone()), ("finish__dots", Some("dots"), CostTier::Rebake));
    assert_eq!(dots.node.as_deref(), Some("finish__dots"));
    assert_eq!(set(&dots.after), BTreeSet::from(["finish__cutout", "shaders"]));
    assert_eq!(set(&dots.slots), BTreeSet::from(["finish__grainmap", "stock"]));
    assert_eq!(dots.params, [ParamTarget::new("finish__dots", "density")]);

    // Slots: the promoted one is the skin's, publicly; a skin slot a sub-skin bake reads costs a rebake.
    let skin = &packed.bundle.skin;
    let spec = |id: &str| skin.slots.iter().find(|spec| spec.id == id).unwrap_or_else(|| panic!("no slot {id}"));
    assert_eq!(spec("stock").cost_estimate.as_ref().map(|estimate| estimate.tier.clone()), Some(CostTier::Rebake));
    assert_eq!(spec("photo").cost_estimate.as_ref().map(|estimate| estimate.tier.clone()), Some(CostTier::Prepare));
    assert!(skin.document.interface.slots.iter().any(|public| public.id == "finish__grainmap"));
    assert!(skin.document.node("finish__dots").is_some());
}

#[test]
fn new_slot_inputs_and_params_rerun_exactly_the_mounted_stages_that_read_them() {
    let files = press();
    let read = |path: &Path| files.read(path);
    let rig = PressRunners::new();
    let (built, _) = bundle_from_skin_source(Path::new(PRESS), &read, None, &BuildOptions::default(), rig.runners()).unwrap();

    let (_, report) = compile(&built, &Remix::default(), &rig.runners()).unwrap();
    assert!(report.ran.is_empty(), "nothing changed: {:?}", report.ran);

    // A new photo re-runs the skin's ml stage, the sub-skin's cutout after it, and the bake after that.
    let (photographed, report) = compile(&built, &with_slot("photo", picture(1)), &rig.runners()).unwrap();
    assert_eq!(sorted(&report.ran), ["finish__cutout", "finish__dots", "segment"]);
    assert!(report.kept.contains(&"shaders".to_string()));

    // The slot the sub-skin promotes, the skin slot it reads as its paper, and its bake-cost param
    // each re-run its bake alone.
    for remix in [
        with_slot("finish__grainmap", picture(2)),
        with_slot("stock", picture(3)),
        with_param("finish__dots/density", json!(0.8)),
    ] {
        let (_, report) = compile(&photographed, &remix, &rig.runners()).unwrap();
        assert_eq!(report.ran, ["finish__dots"], "{remix:?}");
    }
    let last = rig.dots.ran().pop().unwrap();
    assert_eq!(last.id, "finish__dots");

    // A live param of the skin re-runs no stage.
    let (_, report) = compile(&photographed, &with_param("frame/gain", json!(1.5)), &rig.runners()).unwrap();
    assert!(report.ran.is_empty(), "{:?}", report.ran);

    // The mounted stages need their runners as named before the mount.
    let without = Runners::new().with("test/segment", &rig.segment).with("test/cutout", &rig.cutout);
    assert_eq!(
        compile(&photographed, &with_slot("stock", picture(4)), &without).unwrap_err(),
        ExportError::NoRunner { stage: "finish__dots".to_string() }
    );
}

const NEST: &str = "/nest";

/// `nest` mounts `mid` as `inner`; `mid` mounts `grain` as `deep`, whose one pass bakes from its
/// unfilled `noise` slot at a `bake`-cost `amount`.
fn nest() -> Files {
    let reads_source = kernel("    return vec4<f32>(textureSample(source_tex, source_samp, uv).rgb, 1.0);");
    Files::new(
        NEST,
        &[
            (
                "skin.json",
                skin(json!({
                    "format": "dotwork.skin", "version": 1, "id": "nest", "name": "Nest",
                    "runtimeClass": "sandboxed-gpu",
                    "passes": [
                        { "id": "inner", "kind": "skin", "ref": "skins/mid" },
                        { "id": "show", "kind": "wgsl", "entry": "shaders/show.wgsl" }
                    ],
                    "edges": [{ "from": "inner.out", "to": "show.source" }],
                    "output": "show.out"
                })),
            ),
            ("shaders/show.wgsl", reads_source.clone()),
            (
                "skins/mid/skin.json",
                skin(json!({
                    "format": "dotwork.skin", "version": 1, "id": "mid", "name": "Mid",
                    "runtimeClass": "sandboxed-gpu",
                    "passes": [
                        { "id": "deep", "kind": "skin", "ref": "skins/grain" },
                        { "id": "mix", "kind": "wgsl", "entry": "shaders/mix.wgsl" }
                    ],
                    "edges": [{ "from": "deep.out", "to": "mix.source" }],
                    "output": "mix.out"
                })),
            ),
            ("skins/mid/shaders/mix.wgsl", reads_source),
            (
                "skins/mid/skins/grain/skin.json",
                skin(json!({
                    "format": "dotwork.skin", "version": 1, "id": "grain", "name": "Grain",
                    "runtimeClass": "sandboxed-gpu",
                    "slots": [{ "id": "noise", "kind": "image" }],
                    "params": [{ "id": "amount", "type": "number", "min": 0, "max": 1, "step": 0.1, "default": 0.5, "cost": "bake" }],
                    "passes": [{ "id": "speckle", "stage": "bake", "kind": "wgsl", "entry": "shaders/speckle.wgsl" }],
                    "edges": [{ "from": "noise", "to": "speckle.noise" }],
                    "output": "speckle.out"
                })),
            ),
            (
                "skins/mid/skins/grain/shaders/speckle.wgsl",
                kernel("    let n = fract(sin(uv.x * 12.9898 + uv.y * 78.233) * 43758.547);\n    let v = select(0.0, 1.0, n < params.amount);\n    return vec4<f32>(v, v, v, 1.0);"),
            ),
        ],
    )
}

#[test]
fn stages_nested_two_sub_skins_deep_are_namespaced_through_both_mounts() {
    let files = nest();
    let read = |path: &Path| files.read(path);
    let speckle = Recorder::new("speckle-1");
    let runners = || Runners::new().with("speckle", &speckle);
    let (built, report) = bundle_from_skin_source(Path::new(NEST), &read, None, &BuildOptions::default(), runners()).unwrap();
    let ids: Vec<String> = built.bundle.skin.stages.iter().map(|stage| stage.id.clone()).collect();
    assert_eq!(sorted(&ids), ["inner__deep__speckle", "shaders"]);
    assert_eq!(sorted(&report.ran), sorted(&ids));

    let ran = speckle.ran();
    assert_eq!(ran.len(), 1);
    let stage = &ran[0];
    assert_eq!((stage.run.as_deref(), stage.node.as_deref()), (Some("speckle"), Some("inner__deep__speckle")));
    assert_eq!(stage.after, ["shaders"]);
    assert_eq!(stage.slots, ["inner__deep__noise"]);
    assert_eq!(stage.params, [ParamTarget::new("inner__deep__speckle", "amount")]);
    assert!(built.bundle.skin.slots.iter().any(|spec| spec.id == "inner__deep__noise"));

    for remix in [with_slot("inner__deep__noise", picture(5)), with_param("inner__deep__speckle/amount", json!(0.9))] {
        let (_, report) = compile(&built, &remix, &runners()).unwrap();
        assert_eq!(report.ran, ["inner__deep__speckle"], "{remix:?}");
    }
}

#[test]
fn a_build_with_a_remix_hands_every_first_run_the_remixed_inputs() {
    let files = press();
    let read = |path: &Path| files.read(path);
    let rig = PressRunners::new();
    let remix = Remix {
        slots: BTreeMap::from([("photo".to_string(), picture(7)), ("finish__grainmap".to_string(), picture(8))]),
        params: BTreeMap::from([("finish__dots/density".to_string(), json!(0.8))]),
        ..Remix::default()
    };
    let (built, report) =
        bundle_from_skin_source_with_remix(Path::new(PRESS), &read, None, &BuildOptions::default(), &remix, rig.runners())
            .unwrap();
    assert_eq!(sorted(&report.ran), ["finish__cutout", "finish__dots", "segment", "shaders"]);

    // Each runner runs once, and already sees the inputs the build was asked for, not the defaults.
    for recorder in [&rig.segment, &rig.cutout, &rig.dots] {
        let configs = recorder.configs();
        assert_eq!(configs.len(), 1, "{} ran {} times", recorder.name, configs.len());
        let config = &configs[0];
        assert!(config.slots.contains_key("photo") && config.slots.contains_key("finish__grainmap"), "{}: {:?}", recorder.name, config.slots);
        assert_eq!(config.params.get("finish__dots").and_then(|values| values.get("density")), Some(&json!(0.8)), "{}", recorder.name);
    }
    assert_eq!(built.bundle.config.params["finish__dots"]["density"], json!(0.8));

    // What was built is current for those inputs.
    let (_, report) = compile(&built, &Remix::default(), &rig.runners()).unwrap();
    assert!(report.ran.is_empty(), "{:?}", report.ran);
}

const DUO: &str = "/duo";

/// `duo` mounts two sub-skins side by side, the reader first: `print` (as `finish`) takes its
/// `paper` from what `plate` (as `texture`) bakes, and its `source` from the `photo` slot. `plate`'s
/// one pass, `etch`, is a `bake` at a `bake`-cost `depth`, and is its output.
fn duo() -> Files {
    let mut files = vec![
        (
            "skin.json",
            skin(json!({
                "format": "dotwork.skin", "version": 1, "id": "duo", "name": "Duo",
                "runtimeClass": "sandboxed-gpu",
                "slots": [{ "id": "photo", "kind": "image" }],
                "passes": [
                    { "id": "finish", "kind": "skin", "ref": "skins/print", "slots": { "source": "photo", "paper": "texture.out" } },
                    { "id": "texture", "kind": "skin", "ref": "skins/plate" },
                    { "id": "frame", "kind": "wgsl", "entry": "shaders/frame.wgsl" }
                ],
                "edges": [{ "from": "finish.out", "to": "frame.source" }],
                "output": "frame.out"
            })),
        ),
        ("shaders/frame.wgsl", kernel("    return vec4<f32>(textureSample(source_tex, source_samp, uv).rgb, 1.0);")),
        (
            "skins/plate/skin.json",
            skin(json!({
                "format": "dotwork.skin", "version": 1, "id": "plate", "name": "Plate",
                "runtimeClass": "sandboxed-gpu",
                "params": [{ "id": "depth", "type": "number", "min": 0, "max": 1, "step": 0.1, "default": 0.3, "cost": "bake" }],
                "passes": [{ "id": "etch", "stage": "bake", "kind": "wgsl", "entry": "shaders/etch.wgsl" }],
                "output": "etch.out"
            })),
        ),
        (
            "skins/plate/shaders/etch.wgsl",
            kernel("    let line = select(0.0, 1.0, fract(uv.y * 64.0) < params.depth);\n    return vec4<f32>(line, line, line, 1.0);"),
        ),
    ];
    files.extend(print_skin());
    Files::new(DUO, &files)
}

#[test]
fn a_stage_reading_a_sibling_sub_skins_bake_runs_after_it_whatever_the_authored_order() {
    let files = duo();
    let read = |path: &Path| files.read(path);
    let (cutout, dots, etch) = (Recorder::new("cutout-1"), Recorder::new("dots-1"), Recorder::new("etch-1"));
    let runners = || Runners::new().with("test/cutout", &cutout).with("dots", &dots).with("etch", &etch);
    let (built, report) =
        bundle_from_skin_source_with_remix(Path::new(DUO), &read, None, &BuildOptions::default(), &Remix::default(), runners())
            .unwrap();
    let ids: Vec<String> = built.bundle.skin.stages.iter().map(|stage| stage.id.clone()).collect();
    assert_eq!(sorted(&ids), ["finish__cutout", "finish__dots", "shaders", "texture__etch"]);
    assert_eq!(sorted(&report.ran), sorted(&ids));
    assert!(
        stages_ran_before(&report.ran, "texture__etch", "finish__dots"),
        "the bake that reads the sibling's runs after it: {:?}",
        report.ran
    );

    // `finish`'s bake follows `texture`'s, though `finish` is written first; `texture`'s keeps its
    // own runner, param and place after the shared compile.
    let stage = |id: &str| built.bundle.skin.stages.iter().find(|stage| stage.id == id).unwrap().clone();
    assert_eq!(set(&stage("finish__dots").after), BTreeSet::from(["finish__cutout", "shaders", "texture__etch"]));
    let etched = stage("texture__etch");
    assert_eq!((etched.run.as_deref(), etched.after.as_slice()), (Some("etch"), ["shaders".to_string()].as_slice()));
    assert_eq!(etched.params, [ParamTarget::new("texture__etch", "depth")]);
    assert_eq!(stage("finish__cutout").slots, ["photo"]);
    let photo = built.bundle.skin.slots.iter().find(|spec| spec.id == "photo").unwrap();
    assert_eq!(photo.cost_estimate.as_ref().map(|estimate| estimate.tier.clone()), Some(CostTier::Prepare));

    // A new depth re-runs the sibling's bake and the bake reading it; a new photo, only the reader's
    // side.
    let (_, report) = compile(&built, &with_param("texture__etch/depth", json!(0.6)), &runners()).unwrap();
    assert_eq!(sorted(&report.ran), ["finish__dots", "texture__etch"]);
    let (_, report) = compile(&built, &with_slot("photo", picture(9)), &runners()).unwrap();
    assert_eq!(sorted(&report.ran), ["finish__cutout", "finish__dots"]);
    let (_, report) = compile(&built, &Remix::default(), &runners()).unwrap();
    assert!(report.ran.is_empty(), "{:?}", report.ran);
}

/// Whether `first` ran before `then` in a report.
fn stages_ran_before(ran: &[String], first: &str, then: &str) -> bool {
    match (ran.iter().position(|id| id == first), ran.iter().position(|id| id == then)) {
        (Some(first), Some(then)) => first < then,
        _ => false,
    }
}
