//! Authored skin folders (`skin.json`, dotwork.skin/v1) in the workspace: the gallery's skin cards,
//! `workspace.open` of a skin folder or its skin.json (on the desktop, a skin outside the roots
//! grants the folder the designer opened, sub-skins inside it included, until it is let go; what a
//! skin's refs name never widens access), and
//! `workspace.compile` building a skin into a `.dotwork` through the compiler's skin route, with
//! every file read through a store, remix overrides, and the input's and output's revisions checked.
//!
//! The real Currents skin and a small nested fixture, `framed` (a wgsl pass finished by the sub-skin
//! in `skins/tint`), are copied into a throwaway root; nothing in the repository is written.

mod common;

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use common::{copy_dir, repo, spices, text, TempDir};
use dotwork_compiler::export::{PackedBundle, ReadLimits};
use dotwork_studio::{
    AccessPolicy, BundleContainer, CompileOutput, CompileProgress, CompileService, DotworkProject, ExpectedRev,
    FileSystemStore, ManualClock, ProjectData, ProjectKind, ProjectStore, ReadFile, Rev, Roots, WorkspaceConfig,
    WorkspaceHost,
};
use serde_json::{json, Value};

/// The authored Currents skin: skin.json, its one shader, and the module.json it was made from.
fn currents_dir() -> PathBuf {
    repo().join("libs/render-host/assets/modules/currents-wgsl")
}

/// `framed`: a wgsl pass (`base`, using lt::hash) finished by the `skin` pass `finish`, which mounts
/// `skins/tint`, a one-pass sub-skin with a `source` slot.
fn framed_dir() -> PathBuf {
    PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/framed"))
}

/// The spice drawer, as the file store resolves it.
fn drawer() -> PathBuf {
    std::fs::canonicalize(spices()).unwrap()
}

/// A root holding copies of Currents and `framed`, a native host on it with the spice drawer, and
/// room beside the root for things outside it.
struct Space {
    dir: TempDir,
    root: PathBuf,
    host: WorkspaceHost,
}

fn space(label: &str, policy: AccessPolicy) -> Space {
    let dir = TempDir::new(label);
    let root = dir.join("work");
    copy_dir(&currents_dir(), &root.join("currents"));
    copy_dir(&framed_dir(), &root.join("framed"));
    let host = WorkspaceHost::local(WorkspaceConfig { roots: vec![root.clone()], policy, blob_root: Some(dir.join("blobs")) })
        .with_spices_dir(drawer());
    Space { dir, root, host }
}

impl Space {
    fn outside(&self, path: &str) -> PathBuf {
        self.dir.join("elsewhere").join(path)
    }

    /// The same disk, roots and policy, with `compiler` (or none) and the spice drawer.
    fn with_compiler(&self, compiler: Option<Arc<dyn CompileService>>) -> WorkspaceHost {
        let host = WorkspaceHost::new(self.host.store(), self.host.roots().clone(), self.host.policy(), Arc::new(ManualClock::new(0.0)));
        let host = match compiler {
            Some(compiler) => host.with_compiler(compiler),
            None => host,
        };
        host.with_spices_dir(drawer())
    }
}

fn write(path: &Path, bytes: impl AsRef<[u8]>) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, bytes).unwrap();
}

fn refused(result: Result<impl std::fmt::Debug, dotwork_studio::CommandError>, words: &str) {
    match result {
        Ok(value) => panic!("expected a refusal containing {words:?}, got {value:?}"),
        Err(error) => assert!(error.message.contains(words), "{words:?} not in {:?}", error.message),
    }
}

fn no_progress() -> impl FnMut(&CompileProgress) {
    |_: &CompileProgress| {}
}

/// A compile reply's `sources`: each file the build read, with whether it came from the drawer.
fn sources(reply: &Value) -> Vec<(String, bool)> {
    reply["sources"]
        .as_array()
        .unwrap_or_else(|| panic!("no sources in {reply}"))
        .iter()
        .map(|source| (source["path"].as_str().unwrap().to_string(), source["drawer"].as_bool().unwrap()))
        .collect()
}

fn steps(reply: &Value) -> Vec<String> {
    reply["progress"].as_array().unwrap().iter().map(|event| event["step"].as_str().unwrap().to_string()).collect()
}

/// `framed`'s skin.json with its sub-skin mounted from `reference`.
fn framed_with_ref(reference: &str) -> Vec<u8> {
    let mut skin: Value = serde_json::from_slice(&std::fs::read(framed_dir().join("skin.json")).unwrap()).unwrap();
    skin["passes"][1]["ref"] = json!(reference);
    serde_json::to_vec_pretty(&skin).unwrap()
}

// MARK: - Gallery and opening

#[test]
fn skin_folders_list_as_skin_cards_and_their_sub_skins_do_not() {
    let s = space("skin-list", AccessPolicy::LocalDesktop);
    let cards = s.host.list(None, None).unwrap();
    let shown: Vec<(&str, &str, Vec<String>)> =
        cards.iter().map(|card| (card.title.as_str(), card.kind.as_str(), card.tags.clone())).collect();
    assert_eq!(
        shown,
        [
            ("Currents (Tame Impala)", "skin", vec!["wgsl".to_string()]),
            ("Framed", "skin", vec!["wgsl".to_string(), "skin".to_string()]),
        ],
        "skin.json wins over the module.json beside it, and skins/tint inside framed is no card of its own"
    );
    assert_eq!(cards[0].path, s.root.join("currents"));
    assert_eq!(cards[0].id, text(&s.root.join("currents")));

    let reply = s.host.dispatch("workspace.list", &json!({ "kind": "skin", "query": "frame" })).unwrap();
    let projects = reply["projects"].as_array().unwrap();
    assert_eq!(projects.len(), 1);
    assert_eq!((projects[0]["kind"].clone(), projects[0]["path"].clone()), (json!("skin"), json!(text(&s.root.join("framed")))));
    assert!(s.host.list(Some(ProjectKind::Look), None).unwrap().is_empty());
    refused(s.host.dispatch("workspace.list", &json!({ "kind": "skins" })), "skin");
}

#[test]
fn a_skin_opens_by_its_folder_or_its_skin_json() {
    let s = space("skin-open", AccessPolicy::LocalDesktop);
    let folder = s.root.join("currents");
    let skin_json = folder.join("skin.json");
    let rev = Rev::of(&std::fs::read(&skin_json).unwrap());
    for path in [folder.clone(), skin_json.clone()] {
        let opened = s.host.open(&path).unwrap();
        assert_eq!((opened.kind, &opened.path, &opened.file, &opened.rev), (ProjectKind::Skin, &folder, &skin_json, &rev));
        assert!(opened.granted.is_empty(), "nothing inside the roots is granted: {:?}", opened.granted);
        let ProjectData::Skin(project) = &opened.data else { panic!("not a skin") };
        assert_eq!(project.skin.id, "currents");
        assert!(project.problems.is_empty(), "{:?}", project.problems);
        assert_eq!(opened.data.title().as_deref(), Some("Currents (Tame Impala)"));
    }

    let reply = s.host.dispatch("workspace.open", &json!({ "path": text(&skin_json) })).unwrap();
    assert_eq!((reply["kind"].clone(), reply["rev"].clone()), (json!("skin"), json!(rev.as_str())));
    let project = &reply["project"];
    assert_eq!((project["id"].clone(), project["runtimeClass"].clone()), (json!("currents"), json!("sandboxed-gpu")));
    assert_eq!(project["passes"], json!([{ "id": "main", "kind": "wgsl", "stage": "live", "ref": null }]));
    assert_eq!(project["passKinds"], json!(["wgsl"]));
    assert_eq!(project["signals"], json!(["tap", "scroll"]));
    assert_eq!(project["scenes"], json!(["currents-classic", "cyan-wake", "amber-dusk"]));
    assert_eq!(project["output"], json!("main.out"));
    assert!(project["params"].as_array().unwrap().contains(&json!("ink")));
    assert_eq!(project["ok"], json!(true));

    let framed = s.host.open(&s.root.join("framed")).unwrap();
    let ProjectData::Skin(project) = &framed.data else { panic!("not a skin") };
    assert!(project.problems.is_empty(), "{:?}", project.problems);
    assert_eq!(project.skin.passes[1].reference.as_deref(), Some("skins/tint"));
    assert!(framed.granted.is_empty());

    // A skin's JSON under another name is pointed at its folder; workspace.create makes no skins.
    write(&s.root.join("loose/copy.json"), std::fs::read(framed_dir().join("skin.json")).unwrap());
    refused(s.host.open(&s.root.join("loose/copy.json")), "a skin is its folder");
    refused(s.host.create(ProjectKind::Skin, None, "New Skin", &s.root), "A skin is a folder");
}

#[test]
fn a_skin_opened_outside_the_roots_grants_its_own_folder_with_the_sub_skins_inside_until_released() {
    let s = space("skin-outside", AccessPolicy::LocalDesktop);
    let store = s.host.store();
    let framed = s.outside("framed");
    copy_dir(&framed_dir(), &framed);
    let (child, child_shader) = (framed.join("skins/tint/skin.json"), framed.join("skins/tint/shaders/tint.wgsl"));
    assert_eq!(store.read(&child).unwrap_err().kind(), "denied", "nothing outside before an open");

    // Opened as the Finder hands it over, by its skin.json: the folder is granted, and only it.
    let opened = s.host.open(&framed.join("skin.json")).unwrap();
    assert_eq!((opened.kind, &opened.path), (ProjectKind::Skin, &framed));
    assert_eq!(opened.granted.as_slice(), std::slice::from_ref(&framed));
    assert!(store.read(&child).is_ok() && store.read(&child_shader).is_ok(), "the nested sub-skin reads through the folder's grant");

    // While it is open a compile reads the nested sub-skin normally (the probe's host shares the
    // roots); the output still goes inside the roots.
    let probe = Probe::new(vec![child.clone(), child_shader.clone()], None);
    let host = s.with_compiler(Some(probe.clone()));
    let out = s.root.join("framed-outside.dotwork");
    let reply = host
        .dispatch("workspace.compile", &json!({ "input": text(&framed), "out": text(&out), "expectedRev": "absent" }))
        .unwrap();
    let results = probe.results.lock().unwrap().clone();
    assert!(results.iter().all(|(_, result)| result.is_ok()), "{results:?}");
    assert_eq!(
        sources(&reply),
        [(text(&framed.join("skin.json")), false), (text(&child), false), (text(&child_shader), false)]
    );
    refused(host.compile(&framed, &Value::Null, &s.outside("out.dotwork"), &ExpectedRev::Absent, &mut no_progress()), "inside the workspace's roots");
    assert!(!s.outside("out.dotwork").exists());

    // Let go, the folder and everything in it is out of reach again, for reads and compiles.
    s.host.forget(&opened);
    assert!(s.host.roots().opened().is_empty());
    assert_eq!(store.read(&child).unwrap_err().kind(), "denied");
    let again = s.root.join("again.dotwork");
    refused(host.compile(&framed, &Value::Null, &again, &ExpectedRev::Absent, &mut no_progress()), "Can't compile");
    assert!(!again.exists());

    // Opened by its folder: the same single grant, released the same way.
    let opened = s.host.open(&framed).unwrap();
    assert_eq!(opened.granted.as_slice(), std::slice::from_ref(&framed));
    s.host.forget(&opened);
    assert!(s.host.roots().opened().is_empty());

    // A skin.json that doesn't read refuses the open and keeps no grant.
    write(&s.outside("broken/skin.json"), b"{ \"format\": \"dotwork.skin\"");
    refused(s.host.open(&s.outside("broken")), "skin.json");
    assert!(s.host.roots().opened().is_empty());

    // A host that sets its roots opens nothing outside them.
    let hosted = space("skin-outside-hosted", AccessPolicy::RootsOnly);
    copy_dir(&framed_dir(), &hosted.outside("framed"));
    refused(hosted.host.open(&hosted.outside("framed")), "Can't use");
    assert!(hosted.host.roots().opened().is_empty());
}

#[test]
fn a_skin_ref_outside_its_folder_never_widens_access() {
    let s = space("skin-refs", AccessPolicy::LocalDesktop);
    let store = s.host.store();
    let shared = s.outside("shared/tint");
    copy_dir(&framed_dir().join("skins/tint"), &shared);
    write(&s.outside("notes/secret.txt"), b"secret");
    let skin = |name: &str, bytes: Vec<u8>| {
        let folder = s.outside(name);
        copy_dir(&framed_dir().join("shaders"), &folder.join("shaders"));
        write(&folder.join("skin.json"), bytes);
        folder
    };
    let relative = skin("relative", framed_with_ref("../shared/tint"));
    let absolute = skin("absolute", framed_with_ref(&text(&shared.join("skin.json"))));
    let stray = skin("stray", framed_with_ref("../notes"));
    // An invalid skin (a step of 0) is no different.
    let mut broken: Value = serde_json::from_slice(&framed_with_ref(&text(&shared))).unwrap();
    broken["params"][1]["step"] = json!(0);
    let invalid = skin("invalid", serde_json::to_vec_pretty(&broken).unwrap());

    for folder in [&relative, &absolute, &stray, &invalid] {
        let opened = s.host.open(folder).unwrap();
        assert_eq!(opened.granted.as_slice(), std::slice::from_ref(folder), "{} granted what its refs name", folder.display());
        if folder == &invalid {
            let ProjectData::Skin(project) = &opened.data else { panic!("not a skin") };
            assert!(!project.problems.is_empty(), "the fixture should be invalid");
        }
        for unreachable in [shared.join("skin.json"), shared.join("shaders/tint.wgsl"), s.outside("notes/secret.txt")] {
            assert_eq!(store.read(&unreachable).unwrap_err().kind(), "denied", "{} reached {}", folder.display(), unreachable.display());
        }
        s.host.forget(&opened);
    }
    assert!(s.host.roots().opened().is_empty());

    // A compile of the open skin can't read the folder its ref names either: those reads are
    // refused by the store and never become sources.
    let opened = s.host.open(&relative).unwrap();
    let probe = Probe::new(vec![shared.join("skin.json"), shared.join("shaders/tint.wgsl")], None);
    let host = s.with_compiler(Some(probe.clone()));
    let reply = host
        .dispatch(
            "workspace.compile",
            &json!({ "input": text(&relative), "out": text(&s.root.join("relative.dotwork")), "expectedRev": "absent" }),
        )
        .unwrap();
    let results = probe.results.lock().unwrap().clone();
    assert!(results.iter().all(|(_, result)| result.as_ref().is_err_and(|error| error.contains("Can't use"))), "{results:?}");
    assert_eq!(sources(&reply), [(text(&relative.join("skin.json")), false)]);
    s.host.forget(&opened);

    // A ref into the configured roots reads as the roots already allow, with no grant of its own.
    let inside = s.root.join("framed/skins/tint");
    let into_roots = skin("into-roots", framed_with_ref(&text(&inside)));
    let opened = s.host.open(&into_roots).unwrap();
    assert_eq!(opened.granted.as_slice(), std::slice::from_ref(&into_roots));
    let probe = Probe::new(vec![inside.join("skin.json"), inside.join("shaders/tint.wgsl")], None);
    let host = s.with_compiler(Some(probe.clone()));
    let reply = host
        .dispatch(
            "workspace.compile",
            &json!({ "input": text(&into_roots), "out": text(&s.root.join("into-roots.dotwork")), "expectedRev": "absent" }),
        )
        .unwrap();
    let results = probe.results.lock().unwrap().clone();
    assert!(results.iter().all(|(_, result)| result.is_ok()), "{results:?}");
    assert!(sources(&reply).contains(&(text(&inside.join("shaders/tint.wgsl")), false)));
    s.host.forget(&opened);
    assert!(s.host.roots().opened().is_empty());
}

// MARK: - Compiling with dotwork-export

#[test]
fn compile_builds_currents_through_the_store_and_remixes_it() {
    let s = space("skin-currents", AccessPolicy::LocalDesktop);
    let folder = s.root.join("currents");
    let skin_rev = Rev::of(&std::fs::read(folder.join("skin.json")).unwrap());
    let out = s.root.join("out/currents.dotwork");

    let mut seen = Vec::new();
    let reply = s
        .host
        .compile(&folder, &Value::Null, &out, &ExpectedRev::Absent, &mut |event: &CompileProgress| seen.push(event.step))
        .unwrap();
    assert_eq!(seen, ["read", "compile", "pack", "write"]);
    assert_eq!(steps(&reply), seen);
    assert_eq!(
        (reply["input"].clone(), reply["source"].clone(), reply["inputRev"].clone(), reply["compiler"].clone()),
        (json!(text(&folder)), json!("skin"), json!(skin_rev.as_str()), json!("dotwork-export"))
    );
    let written = std::fs::read(&out).unwrap();
    assert_eq!((reply["rev"].clone(), reply["bytes"].clone()), (json!(Rev::of(&written).as_str()), json!(written.len())));

    // Only what the skin names was read, each file through a store: its own two files from the
    // workspace's, its lt:: spices from the drawer's.
    let read = sources(&reply);
    assert_eq!(read[0], (text(&folder.join("skin.json")), false));
    assert!(read.contains(&(text(&folder.join("shaders/currents.wgsl")), false)), "{read:?}");
    for spice in ["hash", "noise"] {
        assert!(read.iter().any(|(path, drawer)| *drawer && path.contains(spice)), "lt::{spice} not from the drawer: {read:?}");
    }
    for (path, in_drawer) in &read {
        let within = if *in_drawer { drawer() } else { folder.clone() };
        assert!(Path::new(path).starts_with(&within), "{path} read from outside {}", within.display());
    }
    assert!(!read.iter().any(|(path, _)| path.ends_with("module.json")), "{read:?}");

    let packed = PackedBundle::from_bytes(&written, None, ReadLimits::default()).unwrap();
    assert!(packed.bundle.receipt.is_some() && reply["receipt"].is_object());
    assert_eq!(s.host.open(&out).unwrap().kind, ProjectKind::Dotwork);

    // Overrides remix the build with the existing remix routine; new targets compile for them.
    let cyan = s.root.join("out/currents-cyan.dotwork");
    let reply = s
        .host
        .dispatch(
            "workspace.compile",
            &json!({
                "input": text(&folder.join("skin.json")),
                "out": text(&cyan),
                "overrides": { "params": { "wake": 0.21 }, "targets": "web,ios" },
                "expectedRev": "absent",
                "inputRev": skin_rev.as_str(),
            }),
        )
        .unwrap();
    assert_eq!(reply["input"], json!(text(&folder)));
    let remixed = PackedBundle::from_bytes(&std::fs::read(&cyan).unwrap(), None, ReadLimits::default()).unwrap();
    assert!(
        remixed.bundle.config.params.values().any(|node| node.get("wake") == Some(&json!(0.21))),
        "{:?}",
        remixed.bundle.config.params
    );
    let ProjectData::Dotwork(project) = s.host.open(&cyan).unwrap().data else { panic!("not a .dotwork") };
    let shaders = &project.bundle.baked.shaders;
    assert!(!shaders.is_empty() && shaders.values().all(|shader| shader.targets.metal_msl.is_some()), "ios needs Metal");
    refused(
        s.host.compile(&folder, &json!({ "colour": 1 }), &s.root.join("out/bad.dotwork"), &ExpectedRev::Absent, &mut no_progress()),
        "No override \"colour\"",
    );
    assert!(!s.root.join("out/bad.dotwork").exists());

    // Never over another file unless the caller says which revision it replaces.
    refused(s.host.compile(&folder, &Value::Null, &out, &ExpectedRev::Absent, &mut no_progress()), "already exists. Nothing was written");
    let stale = ExpectedRev::Is(Rev::of(b"something else"));
    refused(s.host.compile(&folder, &Value::Null, &out, &stale, &mut no_progress()), "Nothing was written");
    assert_eq!(std::fs::read(&out).unwrap(), written);
    let reply = s
        .host
        .dispatch(
            "workspace.compile",
            &json!({ "input": text(&folder), "out": text(&out), "expectedRev": Rev::of(&written).as_str() }),
        )
        .unwrap();
    assert_eq!(reply["path"], json!(text(&out)));

    // Nor from a skin.json that changed since the caller read it.
    let before = std::fs::read(&out).unwrap();
    let old = Rev::of(b"an older skin.json");
    let result = s.host.compile_at(&folder, Some(&old), &Value::Null, &out, &ExpectedRev::Any, &mut no_progress());
    refused(result, "changed since it was read. Nothing was written");
    refused(
        s.host.dispatch("workspace.compile", &json!({ "input": text(&folder), "out": text(&out), "inputRev": "nope" })),
        "nope",
    );
    assert_eq!(std::fs::read(&out).unwrap(), before);

    // Output goes inside the roots, as a .dotwork, never over the input.
    for (target, words) in [
        (s.outside("currents.dotwork"), "inside the workspace's roots"),
        (s.root.join("out/currents.json"), "out must be a .dotwork"),
    ] {
        refused(s.host.compile(&folder, &Value::Null, &target, &ExpectedRev::Absent, &mut no_progress()), words);
        assert!(!target.exists());
    }
}

#[test]
fn compile_builds_a_nested_skin_with_its_sub_skin_read_through_the_store() {
    let s = space("skin-nested", AccessPolicy::LocalDesktop);
    let folder = s.root.join("framed");
    let out = s.root.join("framed.dotwork");
    let reply = s
        .host
        .dispatch(
            "workspace.compile",
            &json!({ "input": text(&folder), "out": text(&out), "overrides": { "params": { "spread": 0.7 } }, "expectedRev": "absent" }),
        )
        .unwrap();
    assert_eq!(steps(&reply), ["read", "compile", "pack", "write"]);
    let read = sources(&reply);
    for file in ["skin.json", "shaders/base.wgsl", "skins/tint/skin.json", "skins/tint/shaders/tint.wgsl"] {
        assert!(read.contains(&(text(&folder.join(file)), false)), "{file} wasn't read through the store: {read:?}");
    }
    assert!(read.iter().any(|(path, drawer)| *drawer && path.contains("hash")), "{read:?}");

    let packed = PackedBundle::from_bytes(&std::fs::read(&out).unwrap(), None, ReadLimits::default()).unwrap();
    assert!(packed.bundle.config.params.values().any(|node| node.get("spread") == Some(&json!(0.7))), "{:?}", packed.bundle.config.params);
    assert!(packed.bundle.baked.shaders.len() >= 2, "the sub-skin's pass is inlined beside the base: {:?}", packed.bundle.baked.shaders.keys());
    assert_eq!(s.host.open(&out).unwrap().kind, ProjectKind::Dotwork);

    // A folder that is neither a skin nor a .dotwork is still refused as before.
    std::fs::create_dir_all(s.root.join("plain")).unwrap();
    refused(s.host.compile(&s.root.join("plain"), &Value::Null, &s.root.join("plain.dotwork"), &ExpectedRev::Absent, &mut no_progress()), "remixes a .dotwork");
}

// MARK: - The compile's reads, without dotwork-export

/// A compiler that builds nothing: it reads the files it is given through `read`, records what came
/// back, optionally changes one file underneath the build (as another editor would), and returns
/// fixed bytes.
struct Probe {
    reads: Vec<PathBuf>,
    touch: Option<PathBuf>,
    results: Mutex<Vec<(PathBuf, Result<usize, String>)>>,
    spices: Mutex<Option<PathBuf>>,
}

impl Probe {
    fn new(reads: Vec<PathBuf>, touch: Option<PathBuf>) -> Arc<Probe> {
        Arc::new(Probe { reads, touch, results: Mutex::new(Vec::new()), spices: Mutex::new(None) })
    }
}

impl CompileService for Probe {
    fn name(&self) -> &'static str {
        "probe"
    }

    fn compile(&self, _: &DotworkProject, _: &Value, _: ReadFile<'_>, _: &mut dyn FnMut(CompileProgress)) -> Result<CompileOutput, String> {
        Err("the probe only builds skins".to_string())
    }

    fn compile_skin(
        &self,
        root: &Path,
        spices: Option<&Path>,
        _: &Value,
        read: ReadFile<'_>,
        progress: &mut dyn FnMut(CompileProgress),
    ) -> Result<CompileOutput, String> {
        *self.spices.lock().unwrap() = spices.map(Path::to_path_buf);
        let mut results = self.results.lock().unwrap();
        for path in &self.reads {
            results.push((path.clone(), read(path).map(|bytes| bytes.len())));
        }
        if let Some(path) = &self.touch {
            std::fs::write(path, b"// changed underneath the build\n").unwrap();
        }
        progress(CompileProgress::new("compile", "Probed", 0.5));
        Ok(CompileOutput {
            bytes: serde_json::to_vec(&json!({ "probe": text(root) })).unwrap(),
            container: BundleContainer::Json,
            ran: Vec::new(),
            kept: Vec::new(),
            skin_hash: String::new(),
            receipt: None,
        })
    }
}

/// Not a compiler that builds skins: it keeps the trait's default.
struct RemixOnly;

impl CompileService for RemixOnly {
    fn name(&self) -> &'static str {
        "remix-only"
    }

    fn compile(&self, _: &DotworkProject, _: &Value, _: ReadFile<'_>, _: &mut dyn FnMut(CompileProgress)) -> Result<CompileOutput, String> {
        Err("unused".to_string())
    }
}

#[test]
fn a_skin_compile_reads_only_through_the_stores_and_writes_nothing_if_a_source_changed() {
    let s = space("skin-probe", AccessPolicy::LocalDesktop);
    let folder = s.root.join("framed");
    let base = folder.join("shaders/base.wgsl");
    let hash = drawer().join("wgsl/hash.wgsl");
    write(&s.outside("secret.txt"), b"secret");
    let probe = Probe::new(vec![base.clone(), hash.clone(), base.clone(), s.outside("secret.txt"), folder.join("missing.wgsl")], None);
    let host = s.with_compiler(Some(probe.clone()));

    let out = s.root.join("probe.dotwork");
    let reply = host.compile(&folder.join("skin.json"), &Value::Null, &out, &ExpectedRev::Absent, &mut no_progress()).unwrap();
    assert_eq!(probe.spices.lock().unwrap().as_deref(), Some(drawer().as_path()), "the compiler is told where the drawer is");
    let results = probe.results.lock().unwrap();
    assert!(results[0].1.is_ok() && results[1].1.is_ok() && results[2].1.is_ok(), "{results:?}");
    assert!(results[3].1.as_ref().is_err_and(|error| error.contains("Can't use")), "outside the roots: {results:?}");
    assert!(results[4].1.is_err(), "{results:?}");
    assert_eq!(
        sources(&reply),
        [(text(&folder.join("skin.json")), false), (text(&base), false), (text(&hash), true)],
        "each file read once, with the store it came through; refused reads build nothing"
    );
    assert_eq!(steps(&reply), ["read", "compile", "write"]);
    assert_eq!((reply["compiler"].clone(), reply["source"].clone()), (json!("probe"), json!("skin")));
    assert_eq!(std::fs::read(&out).unwrap(), serde_json::to_vec(&json!({ "probe": text(&folder) })).unwrap());

    // A source that changes while the build runs keeps the build from being written.
    let touched = Probe::new(vec![base.clone()], Some(base.clone()));
    let host = s.with_compiler(Some(touched));
    let late = s.root.join("late.dotwork");
    refused(host.compile(&folder, &Value::Null, &late, &ExpectedRev::Absent, &mut no_progress()), "changed while it compiled");
    assert!(!late.exists());

    // A compiler that only remixes says so; a build without one says that.
    refused(s.with_compiler(Some(Arc::new(RemixOnly))).compile(&folder, &Value::Null, &late, &ExpectedRev::Absent, &mut no_progress()), "can't build the skin folder");
    refused(s.with_compiler(None).compile(&folder, &Value::Null, &late, &ExpectedRev::Absent, &mut no_progress()), "needs a compiler");
    refused(
        s.with_compiler(None).dispatch("workspace.compile", &json!({ "input": text(&folder), "out": text(&late) })),
        "needs a compiler",
    );
    assert!(!late.exists());
}

#[test]
fn a_drawer_store_that_admits_more_reads_only_inside_the_drawer_folder() {
    let s = space("skin-drawer-bounds", AccessPolicy::LocalDesktop);
    let folder = s.root.join("framed");
    let base = folder.join("shaders/base.wgsl");
    let own = folder.join("spices/wgsl/local.wgsl");
    write(&own, b"fn local() -> f32 { return 1.0; }\n");
    let hash = drawer().join("wgsl/hash.wgsl");
    let elsewhere = s.dir.join("elsewhere");
    let secret = elsewhere.join("secret.txt");
    write(&secret, b"secret");
    // The drawer folder is the spices, but the store it comes with also admits a folder outside
    // both the drawer and the workspace's roots.
    let wide = FileSystemStore::new(Roots::new([drawer(), elsewhere]), s.dir.join("blobs"), AccessPolicy::RootsOnly);
    assert_eq!(wide.read(&secret).map(|stored| stored.bytes).ok(), Some(b"secret".to_vec()), "the drawer's store would read it");

    let probe = Probe::new(vec![base.clone(), own.clone(), hash.clone(), secret.clone()], None);
    let host = WorkspaceHost::new(s.host.store(), s.host.roots().clone(), s.host.policy(), Arc::new(ManualClock::new(0.0)))
        .with_compiler(probe.clone())
        .with_spice_drawer(Arc::new(wide), drawer());
    let out = s.root.join("bounded.dotwork");
    let reply = host.compile(&folder, &Value::Null, &out, &ExpectedRev::Absent, &mut no_progress()).unwrap();
    let results = probe.results.lock().unwrap();
    assert!(results[..3].iter().all(|(_, read)| read.is_ok()), "the skin's own files and the drawer's spice read: {results:?}");
    assert!(
        results[3].1.as_ref().is_err_and(|error| error.contains("Can't use")),
        "outside the drawer folder, only the workspace's store answers, and it refuses: {results:?}"
    );
    assert_eq!(
        sources(&reply),
        [(text(&folder.join("skin.json")), false), (text(&base), false), (text(&own), false), (text(&hash), true)],
        "the drawer's store read only the spice inside its folder"
    );
}
