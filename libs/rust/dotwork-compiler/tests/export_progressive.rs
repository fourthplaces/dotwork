//! The progressive `.dotwork` (docs/export-and-player-api.md §8.7; fourthplaces/dotwork#1, case 1) on
//! a book shaped like a Brushwork one: the `glow` fixture with a real WebP poster and twelve scenes,
//! each baked by a stand-in runner into a WebP backplate and a heavy binary stroke payload.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use dotwork_compiler::export::{
    bundle_from_module_dir, compile, content_hash, encode_webp, hash_hex, publish_progressive, BuildOptions,
    ChunkSource, Container, ExportError, LoadingPlan, NewAsset, PackedBundle, PosterRenderer, PosterStage,
    ProgressiveBundle, ProgressiveOptions, ReadLimits, RenderedFrame, Remix, Runners, SiblingChunks, StageOutput,
    StageRunner, POSTER_ENTRY,
};
use dotwork_runtime::schema::{CostTier, Platform, Preload, Scene, SceneBody, StageSpec, POSTER_RUNNER};
use serde_json::json;

const SCENES: usize = 12;
const PAYLOAD_BYTES: usize = 64 * 1024;
const BACKPLATES: &str = "brushwork/backplates";

fn glow_dir() -> PathBuf {
    PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/glow"))
}

fn spices() -> PathBuf {
    PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../spices"))
}

/// A test double that "renders" a flat colour, standing in for a real GPU host.
struct Flat;

impl PosterRenderer for Flat {
    fn fingerprint(&self) -> String {
        "flat test double 1".to_string()
    }

    fn render(&self, _: &PackedBundle, width: u32, height: u32) -> dotwork_compiler::export::Result<RenderedFrame> {
        Ok(RenderedFrame { width, height, rgba: vec![200; (width * height * 4) as usize], gpu_ms: Some(1.5) })
    }
}

/// A stand-in for Brushwork's per-scene bake: every scene gets a backplate (a real WebP of noise) and
/// a 64 KiB binary stroke payload, both tagged with the scene. `changed` alters one scene's payload.
struct Backplates {
    changed: Option<usize>,
}

impl StageRunner for Backplates {
    fn fingerprint(&self, _: &StageSpec, _: &PackedBundle) -> dotwork_compiler::export::Result<serde_json::Value> {
        Ok(json!({ "runner": "backplates test double 1", "changed": self.changed }))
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
            let mut rgba = noise(32 * 32 * 4);
            for alpha in rgba.iter_mut().skip(3).step_by(4) {
                *alpha = 255;
            }
            let plate = encode_webp(&RenderedFrame { width: 32, height: 32, rgba, gpu_ms: None })
                .map_err(|message| ExportError::Stage { stage: stage.id.clone(), message })?;
            let mut strokes = b"DOTS".to_vec();
            strokes.extend(noise(PAYLOAD_BYTES - 4));
            if self.changed == Some(index) {
                strokes[4] ^= 0xff;
            }
            for (mime_type, bytes) in [("image/webp", plate), ("application/octet-stream", strokes)] {
                assets.push(NewAsset {
                    mime_type: mime_type.to_string(),
                    bytes,
                    preload: None,
                    scene: Some(scene.id.clone()),
                });
            }
        }
        Ok(StageOutput { assets, ..StageOutput::default() })
    }
}

/// The twelve-scene book, compiled through the real pipeline (shaders, poster, backplates).
fn book(changed: Option<usize>) -> PackedBundle {
    let options = BuildOptions { platforms: vec![Platform::Web], poster: true, ..BuildOptions::default() };
    let poster = PosterStage { renderer: &Flat, width: 160, height: 100 };
    let (mut skin, _) =
        bundle_from_module_dir(&glow_dir(), Some(&spices()), &options, Runners::new().with(POSTER_RUNNER, &poster))
            .unwrap();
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
    let backplates = Backplates { changed };
    let runners = Runners::new().with(POSTER_RUNNER, &poster).with(BACKPLATES, &backplates);
    let (packed, report) = compile(&skin, &Remix::default(), &runners).unwrap();
    assert!(report.ran.contains(&"backplates".to_string()), "{report:?}");
    packed
}

fn scene_keys(packed: &PackedBundle, scene: &str) -> BTreeSet<String> {
    let assets = &packed.bundle.baked.assets;
    assets.iter().filter(|(_, asset)| asset.scene.as_deref() == Some(scene)).map(|(key, _)| key.clone()).collect()
}

/// The chunk paths of these assets (inline ones have none).
fn chunks(reader: &ProgressiveBundle, keys: impl IntoIterator<Item = String>) -> BTreeSet<String> {
    keys.into_iter().filter_map(|key| reader.chunk(&key).map(str::to_string)).collect()
}

fn listing(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> =
        fs::read_dir(dir).unwrap().map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned()).collect();
    names.sort();
    names
}

/// Sibling chunks, recording every fetch: what a host over HTTP would have downloaded.
struct Recording {
    inner: SiblingChunks,
    fetched: Arc<Mutex<Vec<String>>>,
}

impl ChunkSource for Recording {
    fn fetch(&self, path: &str, size: u64) -> dotwork_compiler::export::Result<Vec<u8>> {
        self.fetched.lock().unwrap().push(path.to_string());
        self.inner.fetch(path, size)
    }
}

#[test]
fn frame_zero_is_the_manifest_poster_and_first_scene_and_other_scenes_wait() {
    let packed = book(None);
    let dir = tempfile::tempdir().unwrap();
    let manifest = dir.path().join("book.dotwork");
    let report = publish_progressive(&packed, &manifest, &ProgressiveOptions::default()).unwrap();
    assert!(report.reused.is_empty() && report.replaced.is_empty(), "{report:?}");
    assert!(report.written.iter().all(|path| path.starts_with("book.dotwork.assets/")), "{report:?}");

    let fetched = Arc::new(Mutex::new(Vec::new()));
    let source = Recording { inner: SiblingChunks::new(dir.path()), fetched: Arc::clone(&fetched) };
    let text = fs::read(&manifest).unwrap();
    assert_eq!(text.len() as u64, report.manifest_bytes);
    let reader = ProgressiveBundle::from_manifest(&text, Box::new(source), ReadLimits::default()).unwrap();
    assert!(fetched.lock().unwrap().is_empty(), "opening reads the manifest and nothing else");

    let plan = reader.plan().clone();
    let poster = packed.bundle.baked.poster.clone().unwrap();
    assert_eq!(plan.first_scene.as_deref(), Some("scene-00"));
    assert_eq!(plan.scenes.len(), SCENES);
    assert_eq!(plan.initial[0], poster, "the poster comes first");
    let mut frame_zero = scene_keys(&packed, "scene-00");
    frame_zero.insert(poster.clone());
    assert_eq!(plan.initial.iter().cloned().collect::<BTreeSet<_>>(), frame_zero);
    assert_eq!(plan.by_scene.len(), SCENES - 1);
    for index in 1..SCENES {
        let id = format!("scene-{index:02}");
        assert_eq!(plan.scene(&id).len(), 2, "{id}");
        assert_eq!(plan.scene(&id).iter().cloned().collect::<BTreeSet<_>>(), scene_keys(&packed, &id));
    }
    assert!(plan.eager.is_empty() && plan.unscened.is_empty(), "{plan:?}");

    // The poster rides in the manifest: frame zero needs no second read.
    assert_eq!(reader.chunk(&poster), None);
    let poster_bytes = reader.load(&poster).unwrap();
    assert_eq!(image::guess_format(&poster_bytes).unwrap(), image::ImageFormat::WebP);
    assert_eq!(poster_bytes, packed.assets[&poster]);
    assert!(fetched.lock().unwrap().is_empty());

    // Frame zero: the manifest, the poster and scene 0, under the budget this fixture is held to.
    let initial = plan.keys_for(&Preload::Initial, None);
    for (key, bytes) in reader.load_keys(&initial).unwrap() {
        assert_eq!(bytes, packed.assets[&key], "{key}");
    }
    let read: BTreeSet<String> = fetched.lock().unwrap().iter().cloned().collect();
    assert!(!read.is_empty(), "scene 0's stroke payload is a chunk");
    assert_eq!(read, chunks(&reader, scene_keys(&packed, "scene-00")));
    let on_disk: u64 = read.iter().map(|path| fs::metadata(dir.path().join(path)).unwrap().len()).sum();
    assert_eq!(report.manifest_bytes + on_disk, report.initial_bytes);
    assert_eq!(reader.manifest_bytes() + reader.chunk_bytes(&initial), report.initial_bytes);
    assert!(report.initial_bytes < 150_000, "frame zero reads {} bytes", report.initial_bytes);
    let everything = reader.chunk_bytes(&plan.all());
    assert!(everything > (SCENES * PAYLOAD_BYTES) as u64, "the book's chunks hold {everything} bytes");

    // Lazy: scene 1 is prefetched while scene 0 plays (the host keeps what it already has).
    let more: Vec<String> =
        plan.keys_for(&Preload::Lazy, None).into_iter().filter(|key| !initial.contains(key)).collect();
    assert_eq!(more.iter().cloned().collect::<BTreeSet<_>>(), scene_keys(&packed, "scene-01"));
    reader.load_keys(&more).unwrap();
    let mut expected = read.clone();
    expected.extend(chunks(&reader, scene_keys(&packed, "scene-01")));
    assert_eq!(fetched.lock().unwrap().iter().cloned().collect::<BTreeSet<_>>(), expected);

    // Jumping to scene 5 reads scene 5; the next scene is the host's to prefetch.
    assert_eq!(plan.next_scene("scene-05"), Some("scene-06"));
    assert_eq!(plan.prefetch_after("scene-05"), plan.scene("scene-06"));
    assert_eq!(plan.next_scene("scene-11"), None);
    for (key, bytes) in reader.load_keys(plan.scene("scene-05")).unwrap() {
        assert_eq!(bytes, packed.assets[&key], "{key}");
    }
    expected.extend(chunks(&reader, scene_keys(&packed, "scene-05")));
    let fetched_now = fetched.lock().unwrap().clone();
    assert_eq!(fetched_now.iter().cloned().collect::<BTreeSet<_>>(), expected);
    for index in (2..5).chain(6..SCENES) {
        let id = format!("scene-{index:02}");
        let unread = chunks(&reader, scene_keys(&packed, &id));
        assert_eq!(unread.len(), 2, "{id}'s backplate and payload are both chunks");
        for chunk in unread {
            assert!(!fetched_now.contains(&chunk), "{id} wasn't asked for, and its {chunk} was read");
        }
    }

    // A scene whose chunks are gone fails when it is asked for, and only then.
    for chunk in chunks(&reader, scene_keys(&packed, "scene-11")) {
        fs::remove_file(dir.path().join(chunk)).unwrap();
    }
    let reopened = ProgressiveBundle::open(&manifest, ReadLimits::default()).unwrap();
    reopened.load_keys(&reopened.plan().keys_for(&Preload::Lazy, None)).unwrap();
    assert!(reopened.load_keys(reopened.plan().scene("scene-11")).is_err());
    assert!(reopened.load_all().is_err());
}

#[test]
fn publishing_is_stable_and_reads_back_whole() {
    let packed = book(None);
    let dir = tempfile::tempdir().unwrap();
    let manifest = dir.path().join("book.dotwork");
    let first = publish_progressive(&packed, &manifest, &ProgressiveOptions::default()).unwrap();

    // Read eagerly, for editing, either way: the same data that went in.
    assert_eq!(PackedBundle::read_file(&manifest).unwrap(), packed);
    let reader = ProgressiveBundle::open(&manifest, ReadLimits::default()).unwrap();
    assert_eq!(reader.load_all().unwrap(), packed);

    // Every chunk is named by the hash of its bytes.
    let mut named = BTreeSet::new();
    for (key, asset) in &reader.bundle().baked.assets {
        let Some(chunk) = &asset.chunk else { continue };
        let bytes = fs::read(dir.path().join(chunk)).unwrap();
        assert_eq!(content_hash(&bytes), asset.hash, "{key}");
        let stem = Path::new(chunk).file_stem().and_then(|stem| stem.to_str());
        assert_eq!(stem, hash_hex(&asset.hash), "{key}");
        named.insert(chunk.clone());
    }
    assert_eq!(named.into_iter().collect::<Vec<_>>(), first.written);

    // The same book, built again and published elsewhere: the same manifest and the same chunks.
    let other = tempfile::tempdir().unwrap();
    let again = other.path().join("book.dotwork");
    publish_progressive(&book(None), &again, &ProgressiveOptions::default()).unwrap();
    assert_eq!(fs::read(again.as_path()).unwrap(), fs::read(&manifest).unwrap());
    assert_eq!(listing(&other.path().join("book.dotwork.assets")), listing(&dir.path().join("book.dotwork.assets")));

    // Publishing it again over itself writes nothing new and leaves no temporary file.
    let republished = publish_progressive(&packed, &manifest, &ProgressiveOptions::default()).unwrap();
    assert!(republished.written.is_empty() && republished.replaced.is_empty(), "{republished:?}");
    assert_eq!(republished.reused, first.written);
    assert_eq!(listing(dir.path()), ["book.dotwork", "book.dotwork.assets"]);
    assert_eq!(listing(&dir.path().join("book.dotwork.assets")).len(), first.written.len());
}

#[test]
fn a_new_edition_writes_only_new_chunks_and_retries_finish_what_was_torn() {
    let v1 = book(None);
    let v2 = book(Some(7));
    let dir = tempfile::tempdir().unwrap();
    let manifest = dir.path().join("book.dotwork");
    let options = ProgressiveOptions::default();
    let first = publish_progressive(&v1, &manifest, &options).unwrap();
    // A host still holding the first edition's manifest.
    let held = dir.path().join("held.dotwork");
    fs::copy(&manifest, &held).unwrap();

    let second = publish_progressive(&v2, &manifest, &options).unwrap();
    assert_eq!(second.written.len(), 1, "only scene 7's new stroke payload is new: {second:?}");
    assert!(second.replaced.is_empty());
    assert_eq!(second.reused.len(), first.written.len() - 1);
    assert_eq!(PackedBundle::read_file(&manifest).unwrap(), v2);
    let old = ProgressiveBundle::open(&held, ReadLimits::default()).unwrap();
    assert_eq!(old.load_all().unwrap(), v1, "nothing the first edition names was removed");

    // A retry after a crash, before the manifest went in: one chunk never written, one torn.
    fs::remove_file(&manifest).unwrap();
    let mut finished = first.written.clone();
    let missing = finished.pop().unwrap();
    let torn = finished.pop().unwrap();
    fs::remove_file(dir.path().join(&missing)).unwrap();
    let torn_path = dir.path().join(&torn);
    let bytes = fs::read(&torn_path).unwrap();
    fs::write(torn_path.as_path(), &bytes[..bytes.len() / 2]).unwrap();
    let retry = publish_progressive(&v1, &manifest, &options).unwrap();
    assert_eq!(retry.written, [missing]);
    assert_eq!(retry.replaced, [torn]);
    assert_eq!(retry.reused.len(), first.written.len() - 2);
    assert_eq!(PackedBundle::read_file(&manifest).unwrap(), v1);
    assert_eq!(old.load_all().unwrap(), v1);
}

#[test]
fn concurrent_publishers_leave_a_whole_manifest_and_readers_never_miss_a_chunk() {
    let v1 = book(None);
    let v2 = book(Some(3));
    let dir = tempfile::tempdir().unwrap();
    let manifest = dir.path().join("book.dotwork");
    publish_progressive(&v1, &manifest, &ProgressiveOptions::default()).unwrap();
    std::thread::scope(|scope| {
        for publisher in 0..4 {
            let (manifest, v1, v2) = (&manifest, &v1, &v2);
            scope.spawn(move || {
                for turn in 0..3 {
                    let edition = if (publisher + turn) % 2 == 0 { v1 } else { v2 };
                    publish_progressive(edition, manifest, &ProgressiveOptions::default()).unwrap();
                }
            });
        }
        scope.spawn(|| {
            for _ in 0..6 {
                let read = ProgressiveBundle::open(&manifest, ReadLimits::default()).unwrap().load_all().unwrap();
                assert!(read == v1 || read == v2, "a reader sees one whole edition");
            }
        });
    });
    let last = PackedBundle::read_file(&manifest).unwrap();
    assert!(last == v1 || last == v2);
    // Both editions' chunks are all still there, intact.
    for edition in [&v1, &v2] {
        let report = publish_progressive(edition, &manifest, &ProgressiveOptions::default()).unwrap();
        assert!(report.written.is_empty() && report.replaced.is_empty(), "{report:?}");
    }
}

#[test]
fn auto_stays_one_file_and_its_zip_reads_manifest_first_too() {
    let packed = book(None);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book.dotwork");
    packed.write_file(&path, Container::Auto).unwrap();
    assert_eq!(listing(dir.path()), ["book.dotwork"], "Auto writes one file");
    assert!(fs::read(&path).unwrap().starts_with(b"PK\x03\x04"), "binary media make it a ZIP");

    let reader = ProgressiveBundle::open(&path, ReadLimits::default()).unwrap();
    assert!(reader.manifest_bytes() < fs::metadata(&path).unwrap().len() / 4);
    assert_eq!(reader.plan(), &LoadingPlan::new(&packed.bundle));
    let poster = packed.bundle.baked.poster.clone().unwrap();
    assert_eq!(reader.chunk(&poster), Some(POSTER_ENTRY));
    assert_eq!(reader.load(&poster).unwrap(), packed.assets[&poster]);
    assert_eq!(reader.load_all().unwrap(), packed);
    assert_eq!(PackedBundle::read_file(&path).unwrap(), packed);
}

#[test]
fn a_manifest_is_bounded_and_its_chunks_stay_inside() {
    let packed = book(None);
    let dir = tempfile::tempdir().unwrap();
    let manifest = dir.path().join("book.dotwork");
    let report = publish_progressive(&packed, &manifest, &ProgressiveOptions::default()).unwrap();

    let small = ReadLimits { max_manifest_bytes: report.manifest_bytes - 1, ..ReadLimits::default() };
    assert!(matches!(ProgressiveBundle::open(&manifest, small), Err(ExportError::Container(_))));

    let text = fs::read_to_string(manifest.as_path()).unwrap();
    let escaped = text.replace(report.written[0].as_str(), "../outside.bin");
    let source = Box::new(SiblingChunks::new(dir.path()));
    let error = ProgressiveBundle::from_manifest(escaped.as_bytes(), source, ReadLimits::default()).unwrap_err();
    assert!(matches!(error, ExportError::Container(_)), "{error}");

    #[cfg(unix)]
    {
        let linked = dir.path().join("linked.dotwork");
        std::os::unix::fs::symlink(dir.path().join("book.dotwork.assets"), dir.path().join("linked.dotwork.assets"))
            .unwrap();
        let refused = publish_progressive(&packed, &linked, &ProgressiveOptions::default());
        assert!(matches!(refused, Err(ExportError::Refused(_))), "{refused:?}");
        assert!(!linked.exists());
    }
}
