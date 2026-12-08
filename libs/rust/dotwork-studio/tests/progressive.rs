//! A progressive `.dotwork` as the companion exporter publishes it (`publish_progressive`: a JSON
//! manifest with small initial assets inline and the rest as content-addressed chunks in
//! `book.dotwork.assets/`), opened and remixed through the workspace's store: inside the roots, from
//! anywhere on the desktop (granting the manifest and its chunk files only), damaged or pointing
//! elsewhere (refused, granting nothing), and on a memory store. No network: every chunk is a file
//! in a throwaway folder or an entry in a memory store.

mod common;

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use base64::Engine as _;
use common::{glow_dir, seed, spices, text, TempDir};
use dotwork_compiler::export::{
    bundle_from_module_dir, compile, encode_webp, parse_platforms, publish_progressive, BuildOptions, Container,
    ExportError, NewAsset, PackedBundle, ProgressiveOptions, ReadLimits, RenderedFrame, Remix, Runners, StageOutput,
    StageRunner,
};
use dotwork_runtime::schema::{CostTier, Scene, SceneBody, StageSpec};
use dotwork_studio::{
    AccessPolicy, BundleContainer, CompileProgress, EditOrigin, ExpectedRev, ManualClock, MemoryStore, ProjectData,
    ProjectKind, Roots, Studio, WorkspaceConfig, WorkspaceHost,
};
use serde_json::{json, Map, Value};

const SCENES: usize = 3;
/// Bigger than the exporter's default inline limit (8 KiB), so every payload is a chunk.
const PAYLOAD_BYTES: usize = 16 * 1024;
const BACKPLATES: &str = "brushwork/backplates";

/// A stand-in for Brushwork's per-scene bake: each scene gets a backplate (a real lossless WebP of
/// noise, small enough to ride inline when it is initial) and a binary stroke payload (a chunk).
struct Backplates;

impl StageRunner for Backplates {
    fn fingerprint(&self, _: &StageSpec, _: &PackedBundle) -> dotwork_compiler::export::Result<Value> {
        Ok(json!({ "runner": "backplates test double 1" }))
    }

    fn run(&self, stage: &StageSpec, packed: &PackedBundle) -> dotwork_compiler::export::Result<StageOutput> {
        let mut assets = Vec::new();
        for (index, scene) in packed.bundle.skin.document.scenes.iter().enumerate() {
            let mut state = 0x9e37_79b9_7f4a_7c15_u64 ^ (index as u64 + 1);
            let mut noise = |len: usize| -> Vec<u8> {
                (0..len)
                    .map(|_| {
                        state ^= state << 13;
                        state ^= state >> 7;
                        state ^= state << 17;
                        (state >> 32) as u8
                    })
                    .collect()
            };
            let mut rgba = noise(16 * 16 * 4);
            for alpha in rgba.iter_mut().skip(3).step_by(4) {
                *alpha = 255;
            }
            let plate = encode_webp(&RenderedFrame { width: 16, height: 16, rgba, gpu_ms: None })
                .map_err(|message| ExportError::Stage { stage: stage.id.clone(), message })?;
            let mut strokes = b"DOTS".to_vec();
            strokes.extend(noise(PAYLOAD_BYTES - 4));
            for (mime_type, bytes) in [("image/webp", plate), ("application/octet-stream", strokes)] {
                assets.push(NewAsset { mime_type: mime_type.to_string(), bytes, preload: None, scene: Some(scene.id.clone()) });
            }
        }
        Ok(StageOutput { assets, ..StageOutput::default() })
    }
}

/// A book through the real pipeline: the `glow` fixture's shaders for web and Android (a SPIR-V
/// asset), scenes, and a baked backplate stage.
fn book() -> PackedBundle {
    let options = BuildOptions { platforms: parse_platforms("web,android").unwrap(), ..BuildOptions::default() };
    let (mut skin, _) = bundle_from_module_dir(&glow_dir(), Some(&spices()), &options, Runners::new()).unwrap();
    skin.bundle.skin.document.scenes = (0..SCENES)
        .map(|index| Scene {
            id: format!("scene-{index:02}"),
            body: SceneBody { kind: "overrides".into(), ..SceneBody::default() },
            ..Scene::default()
        })
        .collect();
    skin.bundle.skin.stages.push(StageSpec {
        id: "backplates".into(),
        tier: CostTier::Rebake,
        node: None,
        after: Vec::new(),
        slots: Vec::new(),
        params: Vec::new(),
        run: Some(BACKPLATES.into()),
        unknown: Default::default(),
    });
    skin.rehash_skin();
    let (packed, report) = compile(&skin, &Remix::default(), &Runners::new().with(BACKPLATES, &Backplates)).unwrap();
    assert!(report.ran.iter().any(|stage| stage == "backplates"), "{report:?}");
    assert!(packed.assets.len() > SCENES * 2, "the backplates and the shaders' SPIR-V: {:?}", packed.assets.keys());
    packed
}

/// Publishes `packed` as `<folder>/book.dotwork` with the exporter's default layout.
fn publish(packed: &PackedBundle, folder: &Path) -> PathBuf {
    std::fs::create_dir_all(folder).unwrap();
    let manifest = folder.join("book.dotwork");
    publish_progressive(packed, &manifest, &ProgressiveOptions::default()).unwrap();
    manifest
}

/// The chunks a manifest names (relative to its folder) and how many assets ride inline.
fn layout(manifest: &Path) -> (BTreeSet<String>, usize) {
    let json: Value = serde_json::from_slice(&std::fs::read(manifest).unwrap()).unwrap();
    let assets = json["baked"]["assets"].as_object().unwrap();
    let chunks = assets.values().filter_map(|asset| asset["chunk"].as_str().map(str::to_string)).collect();
    let inline = assets.values().filter(|asset| asset["dataBase64"].is_string()).count();
    (chunks, inline)
}

fn edit_assets(manifest: &Path, edit: impl FnOnce(&mut Map<String, Value>)) {
    let mut json: Value = serde_json::from_slice(&std::fs::read(manifest).unwrap()).unwrap();
    edit(json["baked"]["assets"].as_object_mut().unwrap());
    std::fs::write(manifest, serde_json::to_vec_pretty(&json).unwrap()).unwrap();
}

/// Points the first chunked asset at `to(its chunk, every chunk)`.
fn repoint(manifest: &Path, to: fn(&str, &BTreeSet<String>) -> String) {
    let (all, _) = layout(manifest);
    edit_assets(manifest, |assets| {
        let asset = assets.values_mut().find(|asset| asset["chunk"].is_string()).unwrap();
        let own = asset["chunk"].as_str().unwrap().to_string();
        asset["chunk"] = json!(to(&own, &all));
    });
}

/// The biggest chunk file (a stroke payload).
fn a_chunk(manifest: &Path) -> PathBuf {
    let folder = manifest.parent().unwrap();
    let (chunks, _) = layout(manifest);
    chunks.iter().map(|chunk| folder.join(chunk)).max_by_key(|path| std::fs::metadata(path).unwrap().len()).unwrap()
}

fn write(path: &Path, bytes: impl AsRef<[u8]>) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, bytes).unwrap();
}

fn local(dir: &TempDir, root: &Path, policy: AccessPolicy) -> WorkspaceHost {
    std::fs::create_dir_all(root).unwrap();
    WorkspaceHost::local(WorkspaceConfig { roots: vec![root.to_path_buf()], policy, blob_root: Some(dir.join("blobs")) })
}

/// The same store, roots and policy with the portable JSON loader, as a wasm build has.
fn portable(host: &WorkspaceHost) -> WorkspaceHost {
    WorkspaceHost::new(host.store(), host.roots().clone(), host.policy(), Arc::new(ManualClock::new(0.0)))
}

fn refused(result: Result<impl std::fmt::Debug, dotwork_studio::CommandError>, words: &str) {
    match result {
        Ok(value) => panic!("expected a refusal containing {words:?}, got {value:?}"),
        Err(error) => assert!(error.message.contains(words), "{words:?} not in {:?}", error.message),
    }
}

#[test]
fn a_published_book_opens_in_the_studio_and_remixes_through_the_store() {
    let packed = book();
    let dir = TempDir::new("progressive");
    let root = dir.join("work");
    let manifest = publish(&packed, &root.join("pub"));
    let (chunks, inline) = layout(&manifest);
    assert!(chunks.len() >= SCENES && inline >= 1, "chunks and inline assets both: {chunks:?}, {inline} inline");
    assert!(chunks.iter().all(|chunk| chunk.starts_with("book.dotwork.assets/")), "{chunks:?}");

    // The defect this closes: the whole-file reader, given no chunk folder, refuses the manifest.
    let bytes = std::fs::read(&manifest).unwrap();
    assert!(PackedBundle::from_bytes(&bytes, None, ReadLimits::default()).is_err());

    // Both loaders, under both policies: inside the roots nothing is granted.
    for policy in [AccessPolicy::RootsOnly, AccessPolicy::LocalDesktop] {
        let native = local(&dir, &root, policy);
        for (host, name) in [(&native, "dotwork-export"), (&portable(&native), "json")] {
            assert_eq!(host.loader().name(), name);
            let opened = host.open(&manifest).unwrap_or_else(|error| panic!("{name}: {}", error.message));
            assert_eq!(opened.kind, ProjectKind::Dotwork);
            assert!(opened.granted.is_empty(), "{name}: {:?}", opened.granted);
            let ProjectData::Dotwork(project) = &opened.data else { panic!("{name}: not a .dotwork") };
            assert_eq!(project.container, BundleContainer::Progressive, "{name}");
            assert_eq!(project.chunks, chunks.iter().cloned().collect::<Vec<_>>(), "{name}");
            assert_eq!(project.assets, packed.assets, "{name}: every asset, inline or chunk, verified");
            assert_eq!(project.bundle.skin_hash, packed.bundle.skin_hash, "{name}");
            assert!(project.bundle.baked.assets.values().all(|asset| asset.chunk.is_none() && asset.data_base64.is_none()));
        }
    }

    let mut studio = Studio::new(local(&dir, &root, AccessPolicy::LocalDesktop));
    let reply = studio.call(EditOrigin::Designer, "workspace.open", &json!({ "path": text(&manifest) })).unwrap();
    let summary = &reply.result["project"];
    assert_eq!((summary["container"].clone(), summary["chunks"].clone()), (json!("progressive"), json!(chunks.len())));
    assert_eq!(summary["assets"]["count"], json!(packed.assets.len()));
    let Some(ProjectData::Dotwork(typed)) = studio.project(&manifest).map(|project| &project.data) else {
        panic!("the book isn't kept typed");
    };
    assert_eq!(typed.container, BundleContainer::Progressive);

    // A live param re-runs nothing: shaders and backplates are kept, every asset carried over.
    let out = root.join("remix/book-gain.dotwork");
    let request = |out: &Path, overrides: Value| {
        json!({ "input": text(&manifest), "out": text(out), "overrides": overrides, "expectedRev": "absent" })
    };
    let reply = studio.call(EditOrigin::Claude, "workspace.compile", &request(&out, json!({ "params": { "gain": 1.2 } }))).unwrap().result;
    let steps: Vec<&str> = reply["progress"].as_array().unwrap().iter().filter_map(|event| event["step"].as_str()).collect();
    assert_eq!(steps, ["read", "compile", "pack", "write"]);
    assert_eq!(reply["ran"], json!([]), "{reply}");
    let kept: BTreeSet<&str> = reply["kept"].as_array().unwrap().iter().filter_map(Value::as_str).collect();
    assert_eq!(kept, BTreeSet::from(["backplates", "shaders"]));
    assert_eq!(reply["container"], json!("zip"), "the remix is one self-contained file");
    let written = std::fs::read(&out).unwrap();
    let remixed = PackedBundle::from_bytes(&written, None, ReadLimits::default()).unwrap();
    assert_eq!(remixed.assets, packed.assets);
    assert_eq!(remixed.bundle.config.params["main"]["gain"], json!(1.2));
    let reopened = studio.open(&out).unwrap();
    assert_eq!(reopened.result["project"]["container"], json!("zip"));

    // Never over the remix unless the caller says which revision it replaces.
    refused(studio.call(EditOrigin::Claude, "workspace.compile", &request(&out, Value::Null)).map(|reply| reply.result), "already exists");
    assert_eq!(std::fs::read(&out).unwrap(), written);
}

#[test]
fn a_book_opened_from_outside_the_roots_grants_its_manifest_and_chunk_files_only() {
    let packed = book();
    let dir = TempDir::new("progressive-outside");
    let root = dir.join("work");
    let elsewhere = dir.join("elsewhere");
    let manifest = publish(&packed, &elsewhere);
    let (chunks, _) = layout(&manifest);
    let chunk_files: BTreeSet<PathBuf> = chunks.iter().map(|chunk| elsewhere.join(chunk)).collect();
    write(&elsewhere.join("book.dotwork.assets/notes.txt"), b"not a chunk");
    write(&elsewhere.join("secret.txt"), b"secret");

    let host = local(&dir, &root, AccessPolicy::LocalDesktop);
    let store = host.store();
    for path in chunk_files.iter().chain([&manifest]) {
        assert_eq!(store.read(path).unwrap_err().kind(), "denied", "nothing outside before an open");
    }

    let opened = host.open(&manifest).unwrap();
    let mut expected = chunk_files.clone();
    expected.insert(manifest.clone());
    assert_eq!(opened.granted.iter().cloned().collect::<BTreeSet<_>>(), expected, "the manifest and each chunk file it names");
    assert_eq!(opened.granted.len(), expected.len(), "each once");
    let ProjectData::Dotwork(project) = &opened.data else { panic!("not a .dotwork") };
    assert_eq!((project.container, &project.assets), (BundleContainer::Progressive, &packed.assets));
    for path in [elsewhere.join("book.dotwork.assets/notes.txt"), elsewhere.join("secret.txt")] {
        assert_eq!(store.read(&path).unwrap_err().kind(), "denied", "{} isn't part of the book", path.display());
    }

    // Compiling reads what the open granted and writes inside the roots.
    let out = root.join("remix/book.dotwork");
    let overrides = json!({ "params": { "gain": 1.2 } });
    let reply = host.compile(&manifest, &overrides, &out, &ExpectedRev::Absent, &mut |_: &CompileProgress| {}).unwrap();
    assert_eq!(reply["ran"], json!([]));
    assert_eq!(PackedBundle::from_bytes(&std::fs::read(&out).unwrap(), None, ReadLimits::default()).unwrap().assets, packed.assets);

    // Closing takes it all back, and compile can't reach it any more.
    host.forget(&opened);
    assert!(host.roots().opened().is_empty());
    for path in chunk_files.iter().chain([&manifest]) {
        assert_eq!(store.read(path).unwrap_err().kind(), "denied", "{}", path.display());
    }
    let again = root.join("remix/again.dotwork");
    refused(host.compile(&manifest, &Value::Null, &again, &ExpectedRev::Absent, &mut |_: &CompileProgress| {}), "Can't use");
    assert!(!again.exists());

    // A copy of the manifest under another name still reads the chunks it names, and only those.
    // Open beside the original, both hold the chunk files they share, which stay reachable until both
    // have let go of them.
    let held = elsewhere.join("held.dotwork");
    std::fs::copy(&manifest, &held).unwrap();
    let original = host.open(&manifest).unwrap();
    let copy = host.open(&held).unwrap();
    let mut expected = chunk_files.clone();
    expected.insert(held.clone());
    assert_eq!(copy.granted.iter().cloned().collect::<BTreeSet<_>>(), expected, "each open holds what it reads");
    host.forget(&original);
    assert_eq!(store.read(&manifest).unwrap_err().kind(), "denied");
    for path in &chunk_files {
        assert!(store.read(path).is_ok(), "the copy still holds {}", path.display());
    }
    host.forget(&copy);
    assert!(host.roots().opened().is_empty());
    for path in &chunk_files {
        assert_eq!(store.read(path).unwrap_err().kind(), "denied", "{}", path.display());
    }

    // A host that sets its roots opens nothing outside them.
    let hosted = local(&dir, &root, AccessPolicy::RootsOnly);
    refused(hosted.open(&manifest), "Can't use");
    assert!(hosted.roots().opened().is_empty());
}

#[test]
fn a_damaged_or_escaping_book_is_refused_and_grants_nothing() {
    let packed = book();
    let dir = TempDir::new("progressive-damage");
    let root = dir.join("work");
    write(&dir.join("elsewhere/secret.bin"), b"secret");
    let host = local(&dir, &root, AccessPolicy::LocalDesktop);
    let json_host = portable(&host);

    // What a case is called, how it damages a published book, and words the refusal holds.
    type DamageCase = (&'static str, fn(&Path), &'static str);
    let cases: [DamageCase; 8] = [
        (
            "tampered",
            |manifest: &Path| {
                let chunk = a_chunk(manifest);
                let mut bytes = std::fs::read(&chunk).unwrap();
                bytes[10] ^= 0xff;
                std::fs::write(chunk, bytes).unwrap();
            },
            "hash",
        ),
        (
            "truncated",
            |manifest: &Path| {
                let chunk = a_chunk(manifest);
                let bytes = std::fs::read(&chunk).unwrap();
                std::fs::write(chunk, &bytes[..bytes.len() / 2]).unwrap();
            },
            "the manifest declares",
        ),
        ("missing", |manifest: &Path| std::fs::remove_file(a_chunk(manifest)).unwrap(), "Chunk \""),
        ("escaping", |manifest: &Path| repoint(manifest, |_, _| "../secret.bin".to_string()), "beside the manifest"),
        ("climbing", |manifest: &Path| repoint(manifest, |own, _| format!("book.dotwork.assets/../../{own}")), "beside the manifest"),
        ("absolute", |manifest: &Path| repoint(manifest, |_, _| "/etc/hosts".to_string()), "beside the manifest"),
        (
            "another asset's chunk",
            |manifest: &Path| repoint(manifest, |own, all| all.iter().find(|chunk| chunk.as_str() != own).unwrap().clone()),
            "beside the manifest",
        ),
        (
            "unsized",
            |manifest: &Path| {
                edit_assets(manifest, |assets| {
                    let asset = assets.values_mut().find(|asset| asset["chunk"].is_string()).unwrap();
                    asset.as_object_mut().unwrap().remove("bytes");
                })
            },
            "declares no size",
        ),
    ];
    for (label, damage, words) in cases {
        let manifest = publish(&packed, &dir.join("elsewhere").join(label.replace(' ', "-")));
        damage(&manifest);
        for (host, name) in [(&host, "native"), (&json_host, "portable")] {
            match host.open(&manifest) {
                Ok(_) => panic!("{label} ({name}) opened"),
                Err(error) => assert!(error.message.contains(words), "{label} ({name}): {words:?} not in {:?}", error.message),
            }
            assert!(host.roots().opened().is_empty(), "{label} ({name}) left a grant");
        }
    }
    assert_eq!(host.store().read(&dir.join("elsewhere/secret.bin")).unwrap_err().kind(), "denied");

    // Inside the roots, compile refuses a damaged book and writes nothing.
    let manifest = publish(&packed, &root.join("pub"));
    let chunk = a_chunk(&manifest);
    let mut bytes = std::fs::read(&chunk).unwrap();
    bytes[10] ^= 0xff;
    std::fs::write(chunk, bytes).unwrap();
    let out = root.join("remix/book.dotwork");
    refused(host.compile(&manifest, &Value::Null, &out, &ExpectedRev::Absent, &mut |_: &CompileProgress| {}), "Can't compile");
    assert!(!out.exists());
}

#[test]
fn bogus_inline_bytes_are_refused_by_both_loaders() {
    let packed = book();
    let dir = TempDir::new("progressive-inline");
    let root = dir.join("work");
    let bogus = base64::engine::general_purpose::STANDARD.encode(b"not the bytes it declares");

    // The one-file JSON form, every asset inline, one of them replaced.
    let mut whole: Value = serde_json::from_slice(&packed.to_bytes(Container::Json).unwrap()).unwrap();
    let asset = whole["baked"]["assets"].as_object_mut().unwrap().values_mut().next().unwrap();
    asset["dataBase64"] = json!(bogus);
    let one_file = root.join("bogus.dotwork");
    write(&one_file, serde_json::to_vec(&whole).unwrap());

    // A published manifest whose inline (initial) asset was replaced.
    let manifest = publish(&packed, &root.join("pub"));
    edit_assets(&manifest, |assets| {
        let asset = assets.values_mut().find(|asset| asset["dataBase64"].is_string()).unwrap();
        asset["dataBase64"] = json!(bogus);
    });

    let host = local(&dir, &root, AccessPolicy::RootsOnly);
    for path in [&one_file, &manifest] {
        for (host, name) in [(&host, "native"), (&portable(&host), "portable")] {
            match host.open(path) {
                Ok(_) => panic!("{} ({name}) opened", path.display()),
                Err(error) => assert!(error.message.contains("hash"), "{} ({name}): {:?}", path.display(), error.message),
            }
        }
    }
}

#[test]
fn a_memory_store_serves_the_book_to_the_portable_and_native_hosts() {
    let packed = book();
    let dir = TempDir::new("progressive-memory");
    let published = publish(&packed, &dir.join("pub"));
    let (chunks, _) = layout(&published);
    let roots = Roots::new([PathBuf::from("/work")]);
    let memory = Arc::new(MemoryStore::new(roots.clone(), AccessPolicy::RootsOnly));
    seed(&memory, &dir.join("pub"), Path::new("/work/pub"));
    let manifest = PathBuf::from("/work/pub/book.dotwork");

    let json_host = WorkspaceHost::new(memory.clone(), roots.clone(), AccessPolicy::RootsOnly, Arc::new(ManualClock::new(1.0)));
    let opened = json_host.open(&manifest).unwrap();
    let ProjectData::Dotwork(project) = &opened.data else { panic!("not a .dotwork") };
    assert_eq!((project.container, &project.assets, project.chunks.len()), (BundleContainer::Progressive, &packed.assets, chunks.len()));

    // The native host on the same memory store: the studio opens the book and remixes it, and the
    // result is written through the store.
    let native = WorkspaceHost::new(memory.clone(), roots, AccessPolicy::RootsOnly, Arc::new(ManualClock::new(1.0))).with_native_export();
    let mut studio = Studio::new(native);
    assert_eq!(studio.open(&manifest).unwrap().result["project"]["container"], json!("progressive"));
    let out = PathBuf::from("/work/remix/book.dotwork");
    let params = json!({ "input": text(&manifest), "out": text(&out), "overrides": { "params": { "gain": 1.2 } }, "expectedRev": "absent" });
    let reply = studio.call(EditOrigin::Claude, "workspace.compile", &params).unwrap().result;
    assert_eq!((reply["ran"].clone(), reply["container"].clone()), (json!([]), json!("zip")));
    let written = studio.workspace().store().read(&out).unwrap().bytes;
    let remixed = PackedBundle::from_bytes(&written, None, ReadLimits::default()).unwrap();
    assert_eq!(remixed.assets, packed.assets);
    assert_eq!(remixed.bundle.config.params["main"]["gain"], json!(1.2));

    // A chunk changed in the store is caught by both, whatever its name says.
    let chunk = Path::new("/work/pub").join(chunks.iter().next().unwrap());
    let mut bytes = studio.workspace().store().read(&chunk).unwrap().bytes;
    bytes[0] ^= 0xff;
    memory.insert(chunk, bytes);
    for host in [&json_host, studio.workspace()] {
        refused(host.open(&manifest), "hash");
    }
    let again = json!({ "input": text(&manifest), "out": "/work/remix/again.dotwork" });
    refused(studio.call(EditOrigin::Claude, "workspace.compile", &again).map(|reply| reply.result), "Can't compile");
    assert_eq!(studio.workspace().store().read(Path::new("/work/remix/again.dotwork")).unwrap_err().kind(), "not_found");
}
