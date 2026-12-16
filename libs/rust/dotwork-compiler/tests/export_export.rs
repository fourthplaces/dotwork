//! dotwork-export against repository fixtures: the `glow` kernel module in `tests/fixtures`, the
//! render host's starter modules in their shipped layout (`assets/modules/<id>/` beside
//! `assets/compiled/<id>/shader.wgsl`), the example looks, the spice drawer and the bridge.

use std::cell::Cell;
use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};

use dotwork_compiler::export::{
    build::bundle_for_module, bundle_from_module_dir, check_destination, compile, content_hash, is_binary_media,
    kotlin, parse_platforms, published_bundle, read_module, render_host_module,
    swift, typescript, upgrade_skin, web_player, write_atomic, Artwork, BuildOptions, Container, ExportError,
    PackedBundle, PosterRenderer, PosterStage, ReadLimits, RenderedFrame, Remix, Runners, ShaderSource,
    ShaderStage, SlotFill, Staging, StageOutput, StageRunner, POSTER_ENTRY, POSTER_MIME_TYPE,
};
use dotwork_compiler::export::{skin_shader_keys};
use dotwork_runtime::schema::{
    Backend, Platform, PublishedBundle, RuntimeClass, SlotKind, SpirvTarget, StageSpec, ANDROID_GLSL_PRECISION,
    CostTier, POSTER_RUNNER, PUBLISHED_BUNDLE_SCHEMA, SHADERS_RUNNER, SPIRV_MAGIC, SPIRV_MIME_TYPE,
};
use serde_json::json;

fn repo() -> PathBuf {
    PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../.."))
}

fn glow_dir() -> PathBuf {
    PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/glow"))
}

fn spices() -> PathBuf {
    repo().join("libs/spices")
}

fn render_host_assets() -> PathBuf {
    repo().join("libs/render-host/assets")
}

fn build(platforms: &str) -> PackedBundle {
    let options = BuildOptions { platforms: parse_platforms(platforms).unwrap(), ..BuildOptions::default() };
    bundle_from_module_dir(&glow_dir(), Some(&spices()), &options, Runners::new()).unwrap().0
}

#[test]
fn every_platform_gets_its_shader_targets() {
    let packed = build("web,ios,android");
    let bundle = &packed.bundle;
    assert_eq!(bundle.baked.platforms, [Platform::Web, Platform::Ios, Platform::Android]);
    // A module's bundle runs its wgsl target, and says so.
    assert_eq!(bundle.capabilities.clone().expect("capabilities"), json!(["wgsl"]));
    // In memory an asset's bytes sit beside the bundle; sealed for a container it is closed.
    assert_eq!(packed.sealed(Container::Zip).unwrap().problems(), Vec::<String>::new());
    let targets = &bundle.baked.shaders["glow"].targets;
    assert!(targets.wgsl.is_some() && targets.metal_msl.is_some());
    let glsl = targets.glsl_es300.as_deref().unwrap();
    for line in ANDROID_GLSL_PRECISION {
        assert!(glsl.contains(line), "{glsl}");
    }
    let Some(SpirvTarget::Asset(reference)) = &targets.spirv else { panic!("{:?}", targets.spirv) };
    let asset = &bundle.baked.assets[&reference.asset];
    assert_eq!(asset.mime_type, SPIRV_MIME_TYPE);
    let bytes = &packed.assets[&reference.asset];
    assert_eq!(asset.hash, content_hash(bytes));
    assert_eq!(&bytes[..4], &SPIRV_MAGIC.to_le_bytes());
    assert_eq!(reference.words, Some(bytes.len() as u64 / 4));

    let receipt = bundle.receipt.as_ref().unwrap();
    assert_eq!(receipt.skin_hash, bundle.skin_hash);
    assert_eq!(receipt.platforms, bundle.baked.platforms);
    let hashes = &receipt.shader_hashes["glow"];
    assert_eq!(hashes["spirv"], asset.hash);
    assert_eq!(hashes["wgsl"], content_hash(targets.wgsl.as_deref().unwrap().as_bytes()));
    assert!(receipt.input_hashes.contains_key("shaders"));
    assert!(receipt.input_hashes.contains_key("slot:headline"));
    assert_eq!(receipt.gpu_ms, None, "nothing was rendered, so nothing is timed");
}

#[test]
fn web_alone_writes_no_spirv_or_msl() {
    let packed = build("web");
    let targets = &packed.bundle.baked.shaders["glow"].targets;
    assert!(targets.wgsl.is_some() && targets.glsl_es300.is_some());
    assert!(targets.metal_msl.is_none() && targets.spirv.is_none());
    assert!(packed.assets.is_empty());
}

#[test]
fn platforms_parse_and_refuse() {
    assert_eq!(parse_platforms(" web, android ,web").unwrap(), [Platform::Web, Platform::Android]);
    assert!(matches!(parse_platforms("web,tvos"), Err(ExportError::Remix(message)) if message.contains("tvos")));
    assert!(parse_platforms(" , ").is_err());
}

#[test]
fn both_containers_are_deterministic_and_read_back() {
    let packed = build("web,android");
    let again = build("web,android");
    let zip = packed.to_zip().unwrap();
    assert_eq!(zip, again.to_zip().unwrap(), "the same bundle makes the same bytes");
    assert_eq!(PackedBundle::from_bytes(&zip, None, ReadLimits::default()).unwrap(), packed);
    let text = packed.to_json().unwrap();
    assert_eq!(text, again.to_json().unwrap());
    assert_eq!(PackedBundle::from_bytes(text.as_bytes(), None, ReadLimits::default()).unwrap(), packed);

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("glow.dotwork");
    packed.write_file(&path, Container::Zip).unwrap();
    assert_eq!(PackedBundle::read_file(&path).unwrap(), packed);
    let names: Vec<_> = std::fs::read_dir(dir.path()).unwrap().map(|entry| entry.unwrap().file_name()).collect();
    assert_eq!(names, ["glow.dotwork"], "no temporary file is left behind");
}

#[test]
fn a_brushwork_zip_writes_a_compact_deterministic_manifest_that_reads_back() {
    use std::io::Read;
    fn manifest(zip: &[u8]) -> Vec<u8> {
        let mut archive = zip::ZipArchive::new(std::io::Cursor::new(zip)).unwrap();
        let mut text = Vec::new();
        archive.by_name("bundle.json").unwrap().read_to_end(&mut text).unwrap();
        text
    }
    let pretty = build("web,android");
    assert!(manifest(&pretty.to_zip().unwrap()).starts_with(b"{\n"), "other kinds stay pretty");

    let mut packed = pretty.clone();
    packed.bundle.runtime_class = RuntimeClass::Brushwork;
    let zip = packed.to_zip().unwrap();
    assert_eq!(zip, packed.clone().to_zip().unwrap(), "the same bundle makes the same bytes");
    let mut compact = serde_json::to_vec(&packed.sealed(Container::Zip).unwrap()).unwrap();
    compact.push(b'\n');
    assert_eq!(manifest(&zip), compact, "compact JSON with one trailing newline");
    assert_eq!(PackedBundle::from_bytes(&zip, None, ReadLimits::default()).unwrap(), packed);
}

fn zip_of(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let options = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    for (name, bytes) in entries {
        zip.start_file(*name, options).unwrap();
        zip.write_all(bytes).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

#[test]
fn damaged_or_padded_containers_are_refused() {
    let packed = build("android");
    let zip = packed.to_zip().unwrap();
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(zip.as_slice())).unwrap();
    let mut entries: Vec<(String, Vec<u8>)> = Vec::new();
    for index in 0..archive.len() {
        let mut file = archive.by_index(index).unwrap();
        let mut bytes = Vec::new();
        std::io::Read::read_to_end(&mut file, &mut bytes).unwrap();
        entries.push((file.name().to_string(), bytes));
    }
    let read = |entries: &[(String, Vec<u8>)]| {
        let refs: Vec<(&str, &[u8])> = entries.iter().map(|(name, bytes)| (name.as_str(), bytes.as_slice())).collect();
        PackedBundle::from_bytes(&zip_of(&refs), None, ReadLimits::default())
    };
    assert!(read(&entries).is_ok());

    let mut extra = entries.clone();
    extra.push(("player.js".to_string(), b"alert(1)".to_vec()));
    assert!(matches!(read(&extra), Err(ExportError::Container(message)) if message.contains("player.js")));

    let mut escaping = entries.clone();
    escaping.push(("../evil".to_string(), Vec::new()));
    assert!(matches!(read(&escaping), Err(ExportError::Container(message)) if message.contains("isn't a path inside")));

    let mut tampered = entries.clone();
    let spirv = tampered.iter_mut().find(|(name, _)| name.ends_with(".spv")).unwrap();
    spirv.1[20] ^= 1;
    assert!(matches!(read(&tampered), Err(ExportError::Container(message)) if message.contains("hash to")));

    // An asset's declared size is checked against its entry before the entry is read.
    let mut lying = entries.clone();
    let manifest = lying.iter_mut().find(|(name, _)| name == "bundle.json").unwrap();
    let mut raw: serde_json::Value = serde_json::from_slice(&manifest.1).unwrap();
    for asset in raw["baked"]["assets"].as_object_mut().unwrap().values_mut() {
        asset["bytes"] = json!(asset["bytes"].as_u64().unwrap() + 4);
    }
    manifest.1 = serde_json::to_vec(&raw).unwrap();
    assert!(matches!(read(&lying), Err(ExportError::Container(message)) if message.contains("declares")));
    // And a chunk must declare its size and a real content hash at all.
    for (key, value) in [("bytes", serde_json::Value::Null), ("hash", json!("sha256:short"))] {
        let mut undeclared = entries.clone();
        let manifest = undeclared.iter_mut().find(|(name, _)| name == "bundle.json").unwrap();
        let mut raw: serde_json::Value = serde_json::from_slice(&manifest.1).unwrap();
        for asset in raw["baked"]["assets"].as_object_mut().unwrap().values_mut() {
            asset.as_object_mut().unwrap().remove(key);
            if !value.is_null() {
                asset[key] = value.clone();
            }
        }
        manifest.1 = serde_json::to_vec(&raw).unwrap();
        assert!(matches!(read(&undeclared), Err(ExportError::Container(_))), "{key}");
    }

    let limits = ReadLimits { max_entries: 1, ..ReadLimits::default() };
    assert!(PackedBundle::from_bytes(&zip, None, limits).is_err());
}

#[test]
fn a_knob_remix_keeps_the_shaders_and_a_platform_remix_recompiles() {
    let base = build("web");
    let remix = Remix { params: BTreeMap::from([("gain".to_string(), json!(1.2))]), ..Remix::default() };
    let (derived, report) = compile(&base, &remix, &Runners::new()).unwrap();
    assert_eq!((report.ran.len(), report.kept.as_slice()), (0, ["shaders".to_string()].as_slice()));
    assert_eq!(derived.bundle.config.params["main"]["gain"], json!(1.2));
    assert_eq!(derived.bundle.baked.shaders, base.bundle.baked.shaders);

    let remix = Remix { platforms: Some(vec![Platform::Web, Platform::Ios]), ..Remix::default() };
    let (derived, report) = compile(&base, &remix, &Runners::new()).unwrap();
    assert_eq!(report.ran, ["shaders"]);
    assert!(derived.bundle.baked.shaders["glow"].targets.metal_msl.is_some(), "recompiled from the bundle's own WGSL");

    let out_of_range = Remix { params: BTreeMap::from([("gain".to_string(), json!(9))]), ..Remix::default() };
    assert!(matches!(compile(&base, &out_of_range, &Runners::new()), Err(ExportError::Remix(_))));
    let text = Remix { slots: BTreeMap::from([("headline".to_string(), SlotFill::Text("Harbor".into()))]), ..Remix::default() };
    let (derived, _) = compile(&base, &text, &Runners::new()).unwrap();
    assert_ne!(
        derived.bundle.receipt.unwrap().input_hashes["slot:headline"],
        base.bundle.receipt.clone().unwrap().input_hashes["slot:headline"]
    );
}

#[test]
fn a_stage_with_no_runner_is_never_faked() {
    let mut base = build("web");
    base.bundle.skin.stages.push(StageSpec {
        id: "cutout".into(),
        tier: CostTier::Prepare,
        node: None,
        after: Vec::new(),
        slots: vec!["headline".into()],
        params: Vec::new(),
        run: Some("ml/cutout".into()),
        unknown: Default::default(),
    });
    base.rehash_skin();
    let error = compile(&base, &Remix::default(), &Runners::new()).unwrap_err();
    assert_eq!(error, ExportError::NoRunner { stage: "cutout".into() });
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

#[test]
fn a_poster_exists_only_when_a_renderer_drew_it() {
    let options = BuildOptions { platforms: vec![Platform::Web], poster: true, ..BuildOptions::default() };
    let error = bundle_from_module_dir(&glow_dir(), Some(&spices()), &options, Runners::new()).unwrap_err();
    assert_eq!(error, ExportError::NoRunner { stage: "poster".into() });

    let poster = PosterStage { renderer: &Flat, width: 4, height: 2 };
    let runners = Runners::new().with(POSTER_RUNNER, &poster);
    let (packed, _) = bundle_from_module_dir(&glow_dir(), Some(&spices()), &options, runners).unwrap();
    let key = packed.bundle.baked.poster.clone().unwrap();
    assert_eq!(packed.bundle.baked.assets[&key].mime_type, POSTER_MIME_TYPE);
    assert_eq!(image::guess_format(&packed.assets[&key]).unwrap(), image::ImageFormat::WebP);
    let decoded = image::load_from_memory(&packed.assets[&key]).unwrap();
    assert_eq!((decoded.width(), decoded.height()), (4, 2));
    assert_eq!(decoded.to_rgba8().into_raw(), vec![200; 4 * 2 * 4], "lossless: the pixels drawn are the pixels kept");
    assert_eq!(packed.bundle.receipt.as_ref().unwrap().gpu_ms, Some(1.5));

    // In a ZIP the poster is the literal entry poster.webp, hashed like any asset.
    let zip = packed.to_zip().unwrap();
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(zip.as_slice())).unwrap();
    let mut entry = archive.by_name(POSTER_ENTRY).unwrap();
    let mut bytes = Vec::new();
    std::io::Read::read_to_end(&mut entry, &mut bytes).unwrap();
    assert_eq!(content_hash(&bytes), key);
    drop(entry);
    let read = PackedBundle::from_bytes(&zip, None, ReadLimits::default()).unwrap();
    assert_eq!(read.poster(), Some((POSTER_MIME_TYPE, bytes.as_slice())));
    let sealed = packed.sealed(Container::Zip).unwrap();
    assert_eq!(sealed.baked.assets[&key].chunk.as_deref(), Some(POSTER_ENTRY));

    // A different renderer draws the poster again even though nothing it is asked to draw changed.
    struct Newer;
    impl PosterRenderer for Newer {
        fn fingerprint(&self) -> String {
            "flat test double 2".to_string()
        }
        fn render(&self, packed: &PackedBundle, width: u32, height: u32) -> dotwork_compiler::export::Result<RenderedFrame> {
            Flat.render(packed, width, height)
        }
    }
    let newer = PosterStage { renderer: &Newer, width: 4, height: 2 };
    let (_, report) = compile(&packed, &Remix::default(), &Runners::new().with(POSTER_RUNNER, &newer)).unwrap();
    assert_eq!(report.ran, ["poster"]);

    // Changing a knob changes what the poster shows, so the poster runs again; the shaders don't.
    let remix = Remix { params: BTreeMap::from([("gain".to_string(), json!(0.7))]), ..Remix::default() };
    let runners = Runners::new().with(POSTER_RUNNER, &poster);
    let (_, report) = compile(&packed, &remix, &runners).unwrap();
    assert_eq!((report.ran, report.kept), (vec!["poster".to_string()], vec!["shaders".to_string()]));
}

#[test]
fn typescript_follows_the_public_interface() {
    let path = repo().join("libs/render-host/assets/modules/specks-wgsl");
    let bundle = bundle_for_module(&read_module(&path).unwrap(), &BuildOptions::default()).unwrap();
    let text = typescript(&bundle, "specks").unwrap();
    assert!(text.contains("export interface SpecksConfig {"), "{text}");
    assert!(text.contains("    density?: number; // sweet: [14, 36]\n"), "{text}");
    assert!(text.contains("    radius?: number; // sweet: [0.12, 0.34]\n"), "{text}");
    assert!(text.contains("  roles: {\n    accent?: string;\n    ink?: string;\n    paper?: string;\n  };"), "{text}");
    assert!(text.contains("  slots: Record<string, never>;"), "{text}");
    assert!(text.contains("  scenes: 'cobalt-cream' | 'night-gold';"), "{text}");
    assert!(text.contains("  cues: never;\n  parts: never;"), "{text}");
    assert!(text.contains("declare const bundle: DotworkBundleRef<SpecksConfig>;"), "{text}");
}

#[test]
fn native_declarations_escape_and_keep_the_ids() {
    let mut bundle = bundle_for_module(&read_module(&glow_dir()).unwrap(), &BuildOptions::default()).unwrap();
    // Ids that are keywords, collide once spelled, or need escaping.
    for (id, param) in [("default", "gain"), ("in", "ink"), ("rawValue", "mode"), ("raw-value", "gain")] {
        bundle.skin.document.interface.params.push(dotwork_runtime::schema::PublicParam {
            id: id.into(),
            label: None,
            target: dotwork_runtime::schema::ParamTarget::new("main", param),
            unknown: Default::default(),
        });
    }
    bundle.skin.document.scenes[1].id = "say \"$hi\"\n".into();

    let swift = swift(&bundle, "glow").unwrap();
    assert!(swift.starts_with("// Generated by dotwork-export from doc-glow. Do not edit.\n\npublic enum GlowArt {\n"));
    assert!(swift.contains("        case `default` = \"default\"\n"), "{swift}");
    assert!(swift.contains("        case `in` = \"in\"\n"), "{swift}");
    assert!(swift.contains("        case rawValue_ = \"rawValue\"\n"), "{swift}");
    assert!(swift.contains("        case rawValue_2 = \"raw-value\"\n"), "{swift}");
    assert!(swift.contains("= \"say \\\"$hi\\\"\\n\""), "{swift}");
    assert!(swift.contains("        public enum Water: String, CaseIterable, Sendable {\n            case calm = \"calm\""), "{swift}");
    assert!(swift.contains("        public enum Mode: String, CaseIterable, Sendable {\n            case soft = \"soft\"\n            case hardEdge = \"hard edge\""), "{swift}");
    assert!(swift.contains("        public var mode: Choices.Mode? = nil\n"), "{swift}");
    assert!(swift.contains("    public enum Driver {}\n"), "{swift}");

    let kotlin = kotlin(&bundle, "glow", Some("art.glow")).unwrap();
    assert!(kotlin.starts_with("// Generated by dotwork-export from doc-glow. Do not edit.\npackage art.glow\n\nobject GlowArt {\n"));
    assert!(kotlin.contains("        DEFAULT(\"default\"),\n"), "{kotlin}");
    assert!(kotlin.contains("        RAW_VALUE(\"rawValue\"),\n        RAW_VALUE2(\"raw-value\"),\n"), "{kotlin}");
    assert!(kotlin.contains("(\"say \\\"\\$hi\\\"\\n\")"), "{kotlin}");
    assert!(kotlin.contains("        val `in`: String? = null,\n"), "{kotlin}");
    assert!(kotlin.contains("    enum class Driver(val id: String)\n"), "{kotlin}");
    assert!(matches!(dotwork_compiler::export::kotlin(&bundle, "glow", Some("art.fun")), Err(ExportError::Declaration(_))));

    let duplicated = {
        let mut copy = bundle.clone();
        let first = copy.skin.document.interface.params[0].clone();
        copy.skin.document.interface.params.push(first);
        copy
    };
    assert!(matches!(typescript(&duplicated, "glow"), Err(ExportError::Declaration(message)) if message.contains("twice")));
}

#[test]
fn upgrading_the_skin_carries_the_config_and_says_what_changed() {
    let base = build("web");
    let remix = Remix {
        params: BTreeMap::from([("gain".to_string(), json!(1.9)), ("mode".to_string(), json!("hard edge"))]),
        roles: BTreeMap::from([("ink".to_string(), "#e8452c".to_string())]),
        ..Remix::default()
    };
    let (tuned, _) = compile(&base, &remix, &Runners::new()).unwrap();

    let mut newer = build("web");
    let module = newer.bundle.skin.modules.get_mut("glow").unwrap();
    let gain = module.params.iter_mut().find(|param| param.id == "gain").unwrap();
    gain.max = Some(1.5);
    gain.press = Some(dotwork_runtime::schema::PressPolicy::sweet_range(0.4, 1.2));
    // The param stays in the module (its uniform layout is unchanged); only the interface drops it.
    newer.bundle.skin.document.interface.params.retain(|param| param.id != "mode");
    newer.bundle.skin.document.interface.roles.clear();
    newer.rehash_skin();

    let upgraded = upgrade_skin(&tuned, &newer, &Runners::new()).unwrap();
    assert_eq!(
        upgraded.warnings,
        [
            "Public param \"mode\" is gone from the skin.",
            "The sweet range of \"gain\" on node \"main\" moved from [0.5, 1.5] to [0.4, 1.2].",
            "\"gain\" on node \"main\" was tuned to 1.9, outside its new range [0, 1.5]; it is now 1.5.",
            "Colour role \"ink\" is gone; #e8452c was dropped.",
        ]
    );
    let config = &upgraded.bundle.bundle.config;
    assert_eq!(config.params["main"]["gain"], json!(1.5));
    assert_eq!(config.params["main"]["mode"], json!("hard edge"));
    assert!(config.roles.is_empty());
    assert_eq!(upgraded.report.ran, ["shaders"], "the module changed, so its shaders were compiled again");
}

#[test]
fn the_web_player_is_a_sibling_of_the_bundles() {
    let packed = build("web");
    let dir = tempfile::tempdir().unwrap();
    let destination = dir.path().join("site");
    let player = b"export {};\n";
    let artworks = [
        Artwork { name: "glow", bundle: &packed, container: Container::Json },
        Artwork { name: "glow-zip", bundle: &packed, container: Container::Zip },
    ];
    let files = web_player(&destination, "Glow & co", player, &artworks).unwrap();
    assert_eq!(files, ["dotwork-player.js", "glow-zip.dotwork", "glow.dotwork", "index.html"]);
    let html = std::fs::read_to_string(destination.join("index.html")).unwrap();
    assert!(html.contains("<title>Glow &amp; co</title>"));
    assert!(html.contains("<script type=\"module\" src=\"./dotwork-player.js\"></script>"));
    assert!(html.contains("<dotwork-canvas src=\"./glow-zip.dotwork\"></dotwork-canvas>"));
    let bundle = std::fs::read(destination.join("glow.dotwork")).unwrap();
    assert!(!bundle.windows(player.len()).any(|window| window == player), "the player is never inside a bundle");
    let bad = [Artwork { name: "../x", bundle: &packed, container: Container::Json }];
    assert!(web_player(&dir.path().join("other"), "x", player, &bad).is_err());
    assert!(!dir.path().join("other").exists(), "a refused export leaves nothing");
}

/// The render host's starters, in the layout the repository ships: the manifest in
/// `assets/modules/<id>/`, the first-party WGSL in `assets/compiled/<id>/shader.wgsl`.
const STARTERS: [&str; 6] = ["currents-wgsl", "omono-icon-wgsl", "riso-print", "screen-wgsl", "specks-wgsl", "tide-wgsl"];

fn starter(id: &str, platforms: &str) -> dotwork_compiler::export::Result<PackedBundle> {
    let (module_dir, wgsl) = render_host_module(&render_host_assets(), id)?;
    let options =
        BuildOptions { platforms: parse_platforms(platforms)?, compiled_wgsl: Some(wgsl), ..BuildOptions::default() };
    Ok(bundle_from_module_dir(&module_dir, Some(&spices()), &options, Runners::new())?.0)
}

#[test]
fn every_starter_builds_from_the_shipped_layout_with_its_declarations() {
    for id in STARTERS {
        let packed = starter(id, "web,ios,android").unwrap_or_else(|error| panic!("{id}: {error}"));
        let bundle = &packed.bundle;
        assert_eq!(bundle.runtime_class, RuntimeClass::SandboxedGpu, "{id}");
        // A starter migrated to an authored skin.json builds it, its pass's own kernel, even though
        // the call names the module's old compiled WGSL; every other builds that file.
        let authored = render_host_assets().join("modules").join(id).join("skin.json").is_file();
        let key = if authored {
            let keys = skin_shader_keys(bundle).unwrap();
            assert_eq!(keys.len(), 1, "{id}: one wgsl pass");
            keys[0].clone()
        } else {
            id.to_string()
        };
        let shader = &bundle.baked.shaders[&key];
        let targets = &shader.targets;
        assert!(targets.wgsl.is_some() && targets.glsl_es300.is_some() && targets.metal_msl.is_some(), "{id}");
        assert!(matches!(targets.spirv, Some(SpirvTarget::Asset(_))), "{id}");
        assert_eq!(Container::Auto.resolve(&packed), Container::Zip, "{id}: SPIR-V is binary media");
        let zip = packed.to_bytes(Container::Auto).unwrap();
        assert_eq!(PackedBundle::from_bytes(&zip, None, ReadLimits::default()).unwrap(), packed, "{id}");
        // Every shader carries the layouts and binding map of its compile.
        assert!(shader.unknown["packed_layout"].is_object(), "{id}");
        assert!(shader.unknown["binding_map"].is_array(), "{id}");
        let wgsl = targets.wgsl.as_deref().unwrap();
        let shipped = std::fs::read_to_string(render_host_assets().join("compiled").join(id).join("shader.wgsl")).unwrap();
        if authored {
            // The canonical kernel with the generated prelude and the 48-byte frame, not the old file.
            assert!(bundle.skin.recipe.is_some(), "{id}");
            assert!(wgsl.starts_with("// Generated by dotwork-shader"), "{id}");
            assert_ne!(wgsl.trim_end(), shipped.trim_end(), "{id}");
            assert_eq!(shader.unknown["frame_layout"]["size"], 48, "{id}");
        } else {
            // Compiled from the shipped file as it is: complete, libs already linked in.
            assert_eq!(wgsl.trim_end(), shipped.trim_end(), "{id}");
        }

        typescript(bundle, id).unwrap_or_else(|error| panic!("{id}: {error}"));
        swift(bundle, id).unwrap_or_else(|error| panic!("{id}: {error}"));
        kotlin(bundle, id, Some("art.starters")).unwrap_or_else(|error| panic!("{id}: {error}"));
    }
}

#[test]
fn a_shipped_module_without_its_wgsl_fails_as_before() {
    // Currents' manifest alone, as the folder held it before its skin: its entry is not there to read.
    let (module_dir, _) = render_host_module(&render_host_assets(), "currents-wgsl").unwrap();
    let dir = tempfile::tempdir().unwrap();
    std::fs::copy(module_dir.join("module.json"), dir.path().join("module.json")).unwrap();
    let error = bundle_from_module_dir(dir.path(), Some(&spices()), &BuildOptions::default(), Runners::new()).unwrap_err();
    assert!(matches!(&error, ExportError::Stage { stage, .. } if stage == "shaders"), "{error:?}");
    // The folder itself now holds the authored skin, which builds from its own kernel.
    let (packed, _) = bundle_from_module_dir(&module_dir, Some(&spices()), &BuildOptions::default(), Runners::new()).unwrap();
    assert!(packed.bundle.skin.recipe.is_some());
    for id in ["../riso-print", "riso-print/../specks-wgsl", "", "a/b"] {
        assert!(matches!(render_host_module(&render_host_assets(), id), Err(ExportError::Refused(_))), "{id}");
    }
}

#[test]
fn riso_exports_only_with_its_explicit_wgsl_and_carries_no_code() {
    let (module_dir, wgsl) = render_host_module(&render_host_assets(), "riso-print").unwrap();
    let refused = bundle_from_module_dir(&module_dir, Some(&spices()), &BuildOptions::default(), Runners::new()).unwrap_err();
    assert!(matches!(&refused, ExportError::Refused(message) if message.contains("has no wgsl target")), "{refused:?}");

    let packed = starter("riso-print", "web,ios,android").unwrap();
    let bundle = &packed.bundle;
    assert_eq!(bundle.runtime_class, RuntimeClass::SandboxedGpu);
    let module = &bundle.skin.modules["riso-print"];
    let backends: Vec<_> = module.targets.iter().map(|target| target.backend.clone()).collect();
    assert_eq!(backends, [Backend::Wgsl, Backend::Metal], "the webgl2 renderer.js target is left out");
    assert_eq!(module.targets[0].entry.as_deref(), Some("shader.wgsl"));
    assert!(module.targets.iter().all(|target| target.entry.as_deref() != Some("renderer.js")));
    assert!(bundle.baked.assets.values().all(|asset| !asset.mime_type.contains("javascript")));
    let compiled = bundle.baked.shaders["riso-print"].targets.wgsl.as_deref().unwrap();
    assert_eq!(compiled.trim_end(), std::fs::read_to_string(wgsl).unwrap().trim_end(), "the first-party WGSL, as shipped");

    let slots: Vec<_> = bundle.skin.slots.iter().map(|slot| (slot.id.as_str(), slot.kind.clone())).collect();
    assert_eq!(slots, [("source", SlotKind::Image), ("mask", SlotKind::Mask), ("headline", SlotKind::Text)]);
    assert_eq!(bundle.skin.slots[2].unknown.get("placeholder"), Some(&json!("BRUSHWORK")));
    assert_eq!(bundle.skin.document.interface.slots.len(), 3);
}

#[cfg(unix)]
#[test]
fn a_render_host_link_out_of_the_assets_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let outside = dir.path().join("outside");
    std::fs::create_dir_all(&outside).unwrap();
    std::fs::write(outside.join("module.json"), std::fs::read(glow_dir().join("module.json")).unwrap()).unwrap();
    let assets = dir.path().join("assets");
    std::fs::create_dir_all(assets.join("modules/glow")).unwrap();
    std::fs::create_dir_all(assets.join("compiled/glow")).unwrap();
    std::os::unix::fs::symlink(outside.join("module.json"), assets.join("modules/glow/module.json")).unwrap();
    std::fs::write(assets.join("compiled/glow/shader.wgsl"), "fn shade(uv: vec2<f32>) -> vec4<f32> { return vec4<f32>(uv, 0.0, 1.0); }\n").unwrap();
    let error = render_host_module(&assets, "glow").unwrap_err();
    assert!(matches!(&error, ExportError::Refused(message) if message.contains("leads outside")), "{error:?}");
}

#[test]
fn omono_exposes_its_surface_inputs_as_slots() {
    let packed = starter("omono-icon-wgsl", "web").unwrap();
    let bundle = &packed.bundle;
    let slots: Vec<_> = bundle.skin.slots.iter().map(|slot| (slot.id.as_str(), slot.kind.clone())).collect();
    assert_eq!(slots, [("source", SlotKind::Image), ("mask", SlotKind::Mask)]);
    for slot in &bundle.skin.slots {
        assert_eq!(slot.target.as_ref().map(|target| (target.node.as_str(), target.port.as_str())), Some(("main", slot.id.as_str())));
    }
    let public: Vec<_> = bundle.skin.document.interface.slots.iter().map(|slot| (slot.id.as_str(), slot.kind.clone())).collect();
    assert_eq!(public, slots);

    let text = typescript(bundle, "omono").unwrap();
    assert!(text.contains("  slots: {\n    source?: unknown;\n    mask?: unknown;\n  };"), "{text}");
    let swift = swift(bundle, "omono").unwrap();
    assert!(swift.contains("case source = \"source\"") && swift.contains("case mask = \"mask\""), "{swift}");
    let kotlin = kotlin(bundle, "omono", None).unwrap();
    assert!(kotlin.contains("SOURCE(\"source\")") && kotlin.contains("MASK(\"mask\")"), "{kotlin}");
}

#[test]
fn an_explicit_slot_keeps_its_press_metadata() {
    let mut module = read_module(&glow_dir()).unwrap();
    let headline = module.inputs.as_mut().unwrap().iter_mut().find(|input| input.id == "headline").unwrap();
    let press = &mut headline.slot.as_mut().unwrap().unknown;
    press.insert("minChars".into(), json!(2));
    press.insert("max_chars".into(), json!(24));
    press.insert("accepts".into(), json!(["headline", "title"]));
    press.insert("costEstimate".into(), json!({ "tier": "live", "ms": 4 }));
    press.insert("tone".into(), json!("loud"));
    let bundle = bundle_for_module(&module, &BuildOptions::default()).unwrap();
    let slot = bundle.skin.slots.iter().find(|slot| slot.id == "headline").unwrap();
    assert_eq!((slot.min_chars, slot.max_chars), (Some(2), Some(24)));
    assert_eq!(slot.accepts.as_deref(), Some(["headline".to_string(), "title".to_string()].as_slice()));
    let cost = slot.cost_estimate.as_ref().unwrap();
    assert_eq!((cost.tier.clone(), cost.ms), (CostTier::Live, Some(4.0)));
    assert_eq!(slot.unknown.get("placeholder"), Some(&json!("Say it")));
    assert_eq!(slot.unknown.get("tone"), Some(&json!("loud")));
    let written = serde_json::to_value(slot).unwrap();
    assert_eq!(written["minChars"], json!(2));
    assert!(written.get("min_chars").is_none() && written.get("max_chars").is_none());

    let mut wrong = read_module(&glow_dir()).unwrap();
    let headline = wrong.inputs.as_mut().unwrap().iter_mut().find(|input| input.id == "headline").unwrap();
    headline.slot.as_mut().unwrap().unknown.insert("minChars".into(), json!("two"));
    let error = bundle_for_module(&wrong, &BuildOptions::default()).unwrap_err();
    assert!(matches!(&error, ExportError::Refused(message) if message.contains("minChars")), "{error:?}");
}

#[test]
fn auto_is_zip_exactly_when_the_bundle_holds_binary_media() {
    assert_eq!(Container::default(), Container::Auto);
    for (mime, binary) in [
        ("application/json", false),
        ("text/plain; charset=utf-8", false),
        ("application/ld+json", false),
        ("image/webp", true),
        ("image/png", true),
        (SPIRV_MIME_TYPE, true),
        ("model/gltf-binary", true),
    ] {
        assert_eq!(is_binary_media(mime), binary, "{mime}");
    }
    let shaders_only = build("web");
    assert_eq!(Container::Auto.resolve(&shaders_only), Container::Json);
    let text = shaders_only.to_bytes(Container::Auto).unwrap();
    assert!(text.starts_with(b"{"), "a shader-only bundle stays readable JSON");
    assert_eq!(text, shaders_only.to_bytes(Container::Json).unwrap());

    let with_spirv = build("web,android");
    assert_eq!(Container::Auto.resolve(&with_spirv), Container::Zip);
    let zip = with_spirv.to_bytes(Container::Auto).unwrap();
    assert!(zip.starts_with(b"PK\x03\x04"));
    assert_eq!(zip, with_spirv.to_zip().unwrap());
    let sealed = with_spirv.sealed(Container::Auto).unwrap();
    assert!(sealed.baked.assets.values().all(|asset| asset.chunk.is_some() && asset.data_base64.is_none()));

    // The web player writes each artwork in its own container by default.
    let dir = tempfile::tempdir().unwrap();
    let artworks = [
        Artwork { name: "plain", bundle: &shaders_only, container: Container::Auto },
        Artwork { name: "mobile", bundle: &with_spirv, container: Container::default() },
    ];
    web_player(&dir.path().join("site"), "Auto", b"export {};\n", &artworks).unwrap();
    assert!(std::fs::read(dir.path().join("site/plain.dotwork")).unwrap().starts_with(b"{"));
    assert!(std::fs::read(dir.path().join("site/mobile.dotwork")).unwrap().starts_with(b"PK"));
}

#[test]
fn render_bundle_v2_carries_the_tuned_skin() {
    use base64::Engine as _;
    let base = build("web,android");
    let remix = Remix {
        params: BTreeMap::from([("gain".to_string(), json!(1.2))]),
        roles: BTreeMap::from([("ink".to_string(), "#e8452c".to_string())]),
        slots: BTreeMap::from([("headline".to_string(), SlotFill::Text("Harbor".into()))]),
        seed: Some("s1".into()),
        ..Remix::default()
    };
    let (tuned, _) = compile(&base, &remix, &Runners::new()).unwrap();
    let published = published_bundle(&tuned).unwrap();
    let bundle = &published.bundle;
    assert_eq!(bundle.schema, PUBLISHED_BUNDLE_SCHEMA);
    let node = &bundle.document.nodes[0];
    assert_eq!((node.params["gain"].clone(), node.params["ink"].clone()), (json!(1.2), json!("#e8452c")));
    assert_eq!(bundle.modules, tuned.bundle.skin.modules);
    assert_eq!(bundle.shaders, tuned.bundle.baked.shaders);
    let Some(SpirvTarget::Asset(reference)) = &bundle.shaders["glow"].targets.spirv else { panic!() };
    let asset = &bundle.assets[&reference.asset];
    assert_eq!(asset.mime_type, SPIRV_MIME_TYPE);
    let bytes = base64::engine::general_purpose::STANDARD.decode(&asset.data_base64).unwrap();
    assert_eq!(bytes, tuned.assets[&reference.asset]);
    assert_eq!(bundle.slot_assets, None, "glow has no image or mask slot");
    assert!(published.warnings.iter().any(|warning| warning.contains("Slot \"headline\"'s text was left out")), "{:?}", published.warnings);
    assert!(published.warnings.iter().any(|warning| warning.contains("The seed \"s1\" was left out")), "{:?}", published.warnings);
    assert_eq!(PublishedBundle::from_json(&bundle.to_json()).unwrap(), *bundle);
    let wire = serde_json::to_value(bundle).unwrap();
    assert!(wire["assets"][&reference.asset].get("data_base64").is_some(), "the render host's snake_case wire");

    let mut code = tuned.clone();
    code.bundle.runtime_class = RuntimeClass::WebFrame;
    code.rehash_skin();
    assert!(published_bundle(&code).is_err());
}

/// The glow module copied into a temporary folder, linking a spice of its own.
fn spiced_glow(dir: &Path) -> PathBuf {
    let module_dir = dir.join("glow");
    std::fs::create_dir_all(module_dir.join("spices/wgsl")).unwrap();
    let mut manifest: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(glow_dir().join("module.json")).unwrap()).unwrap();
    manifest["targets"][0]["libs"] = json!(["lt::tint"]);
    std::fs::write(module_dir.join("module.json"), serde_json::to_string_pretty(&manifest).unwrap()).unwrap();
    std::fs::copy(glow_dir().join("shader.wgsl"), module_dir.join("shader.wgsl")).unwrap();
    std::fs::write(module_dir.join("spices/wgsl/tint.wgsl"), "fn tint_level(x: f32) -> f32 {\n    return x;\n}\n").unwrap();
    module_dir
}

#[test]
fn the_same_manifest_with_changed_wgsl_or_spice_rebakes_and_a_knob_does_not() {
    let dir = tempfile::tempdir().unwrap();
    let module_dir = spiced_glow(dir.path());
    let options = BuildOptions { platforms: vec![Platform::Web], ..BuildOptions::default() };
    let (packed, report) = bundle_from_module_dir(&module_dir, None, &options, Runners::new()).unwrap();
    assert_eq!(report.ran, ["shaders"]);
    assert!(packed.bundle.baked.shaders["glow"].targets.wgsl.as_deref().unwrap().contains("fn tint_level"));
    let stage = ShaderStage {
        spices_dir: None,
        sources: BTreeMap::from([("glow".to_string(), ShaderSource::Folder(module_dir.clone()))]),
    };
    let runners = Runners::new().with(SHADERS_RUNNER, &stage);

    // Nothing changed: kept, through the folder and through the bundle's own WGSL alike.
    let (_, report) = compile(&packed, &Remix::default(), &runners).unwrap();
    assert_eq!((report.ran.len(), report.kept.as_slice()), (0, ["shaders".to_string()].as_slice()));
    let (_, report) = compile(&packed, &Remix::default(), &Runners::new()).unwrap();
    assert_eq!(report.kept, ["shaders"]);
    // A live knob never recompiles.
    let knob = Remix { params: BTreeMap::from([("gain".to_string(), json!(1.3))]), ..Remix::default() };
    let (_, report) = compile(&packed, &knob, &runners).unwrap();
    assert_eq!(report.kept, ["shaders"]);

    // The manifest is the same; the spice changed.
    std::fs::write(
        module_dir.join("spices/wgsl/tint.wgsl"),
        "fn tint_level(x: f32) -> f32 {\n    return x * 0.5;\n}\n",
    )
    .unwrap();
    let (spiced, report) = compile(&packed, &Remix::default(), &runners).unwrap();
    assert_eq!(report.ran, ["shaders"]);
    assert!(spiced.bundle.baked.shaders["glow"].targets.wgsl.as_deref().unwrap().contains("x * 0.5"));
    assert_ne!(spiced.bundle.skin_hash, packed.bundle.skin_hash, "skinHash follows the WGSL");

    // The manifest is the same; the WGSL changed.
    let shader = std::fs::read_to_string(module_dir.join("shader.wgsl")).unwrap();
    std::fs::write(module_dir.join("shader.wgsl"), shader.replace("uv * params.gain", "uv * params.gain * 0.5")).unwrap();
    let (edited, report) = compile(&spiced, &Remix::default(), &runners).unwrap();
    assert_eq!(report.ran, ["shaders"]);
    assert!(edited.bundle.baked.shaders["glow"].targets.wgsl.as_deref().unwrap().contains("params.gain * 0.5"));
    let (_, report) = compile(&edited, &Remix::default(), &runners).unwrap();
    assert_eq!(report.kept, ["shaders"], "and once rebaked it is current");
}

/// A stand-in for an AI/ML stage that counts its runs.
struct Counting {
    model: &'static str,
    runs: Cell<u32>,
}

impl StageRunner for Counting {
    fn fingerprint(&self, _: &StageSpec, _: &PackedBundle) -> dotwork_compiler::export::Result<serde_json::Value> {
        Ok(json!({ "model": self.model }))
    }

    fn run(&self, _: &StageSpec, _: &PackedBundle) -> dotwork_compiler::export::Result<StageOutput> {
        self.runs.set(self.runs.get() + 1);
        Ok(StageOutput::default())
    }
}

#[test]
fn an_ml_stage_reruns_for_its_inputs_or_its_runner_never_for_a_knob() {
    let mut base = build("web");
    base.bundle.skin.stages.push(StageSpec {
        id: "cutout".into(),
        tier: CostTier::Prepare,
        node: None,
        after: Vec::new(),
        slots: vec!["headline".into()],
        params: Vec::new(),
        run: Some("ml/cutout".into()),
        unknown: Default::default(),
    });
    base.rehash_skin();
    let v1 = Counting { model: "cutout-1", runs: Cell::new(0) };
    let (cut, report) = compile(&base, &Remix::default(), &Runners::new().with("ml/cutout", &v1)).unwrap();
    assert_eq!((report.ran.as_slice(), v1.runs.get()), (["cutout".to_string()].as_slice(), 1));
    let output = cut.bundle.baked.outputs.iter().find(|output| output.stage == "cutout").unwrap();
    assert!(output.runner_hash.is_some());
    assert!(cut.bundle.receipt.as_ref().unwrap().input_hashes.contains_key("runner:cutout"));

    let knob = Remix { params: BTreeMap::from([("gain".to_string(), json!(0.9))]), ..Remix::default() };
    let (_, report) = compile(&cut, &knob, &Runners::new().with("ml/cutout", &v1)).unwrap();
    assert_eq!((report.kept.len(), v1.runs.get()), (2, 1), "a knob reruns neither the model nor the shaders");
    // Without its runner a current output is kept as it is.
    let (_, report) = compile(&cut, &knob, &Runners::new()).unwrap();
    assert!(report.kept.contains(&"cutout".to_string()));

    let v2 = Counting { model: "cutout-2", runs: Cell::new(0) };
    let (_, report) = compile(&cut, &Remix::default(), &Runners::new().with("ml/cutout", &v2)).unwrap();
    assert_eq!((report.ran.as_slice(), v2.runs.get()), (["cutout".to_string()].as_slice(), 1));

    let slot = Remix { slots: BTreeMap::from([("headline".to_string(), SlotFill::Text("Harbor".into()))]), ..Remix::default() };
    let (_, report) = compile(&cut, &slot, &Runners::new().with("ml/cutout", &v1)).unwrap();
    assert_eq!((report.ran.as_slice(), v1.runs.get()), (["cutout".to_string()].as_slice(), 2));
    assert_eq!(compile(&cut, &slot, &Runners::new()).unwrap_err(), ExportError::NoRunner { stage: "cutout".into() });
}

#[test]
fn staging_keeps_every_write_inside_the_export() {
    let dir = tempfile::tempdir().unwrap();
    let destination = dir.path().join("out");
    let mut staging = Staging::new(&destination).unwrap();
    for bad in ["../x", "/etc/x", "a/../../x", "a/./b", "a//b", "c:x", "a\\b", ""] {
        assert!(matches!(staging.path(bad), Err(ExportError::Refused(_))), "{bad:?}");
        assert!(staging.write(bad, b"x").is_err(), "{bad:?}");
    }
    staging.write("ok/file.txt", b"kept").unwrap();
    assert_eq!(staging.read("ok/file.txt").unwrap(), b"kept");

    #[cfg(unix)]
    {
        let source = dir.path().join("source");
        std::fs::create_dir_all(&source).unwrap();
        std::fs::write(dir.path().join("secret.txt"), b"secret").unwrap();
        std::os::unix::fs::symlink(dir.path().join("secret.txt"), source.join("link.txt")).unwrap();
        let error = staging.copy(&source, &source.join("link.txt"), "copied.txt").unwrap_err();
        assert!(matches!(&error, ExportError::Refused(message) if message.contains("leads outside")), "{error:?}");
        std::fs::write(source.join("inside.txt"), b"inside").unwrap();
        staging.copy(&source, &source.join("inside.txt"), "inside.txt").unwrap();
    }
    let files = staging.commit().unwrap();
    assert!(files.contains(&"ok/file.txt".to_string()));
    assert_eq!(std::fs::read(destination.join("ok/file.txt")).unwrap(), b"kept");
    let leftovers: Vec<_> = std::fs::read_dir(dir.path())
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|name| name.contains(".export-"))
        .collect();
    assert!(leftovers.is_empty(), "{leftovers:?}");
}

#[test]
fn destinations_are_new_or_empty_real_folders() {
    let dir = tempfile::tempdir().unwrap();
    check_destination(&dir.path().join("new")).unwrap();
    check_destination(dir.path()).unwrap();
    std::fs::write(dir.path().join("file"), b"x").unwrap();
    assert!(matches!(check_destination(&dir.path().join("file")), Err(ExportError::Refused(_))));
    assert!(matches!(check_destination(dir.path()), Err(ExportError::Refused(message)) if message.contains("isn't empty")));
    #[cfg(unix)]
    {
        let empty = dir.path().join("empty");
        std::fs::create_dir_all(&empty).unwrap();
        std::os::unix::fs::symlink(empty.as_path(), dir.path().join("link")).unwrap();
        let error = check_destination(&dir.path().join("link")).unwrap_err();
        assert!(matches!(&error, ExportError::Refused(message) if message.contains("symbolic link")), "{error:?}");
        assert!(Staging::new(&dir.path().join("link")).is_err());
    }
}

#[test]
fn atomic_writes_replace_whole_files_and_leave_nothing_behind() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("art.dotwork");
    write_atomic(&path, b"one").unwrap();
    write_atomic(&path, b"two, longer").unwrap();
    assert_eq!(std::fs::read(path.as_path()).unwrap(), b"two, longer");
    let names: Vec<_> = std::fs::read_dir(dir.path()).unwrap().map(|entry| entry.unwrap().file_name()).collect();
    assert_eq!(names, ["art.dotwork"]);
    std::fs::create_dir_all(dir.path().join("folder")).unwrap();
    assert!(matches!(write_atomic(&dir.path().join("folder"), b"x"), Err(ExportError::Refused(_))));
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(path.as_path(), dir.path().join("link")).unwrap();
        assert!(matches!(write_atomic(&dir.path().join("link"), b"x"), Err(ExportError::Refused(_))));
        assert_eq!(std::fs::read(path.as_path()).unwrap(), b"two, longer", "the link's target is untouched");
    }
}

#[test]
fn script_artifacts_roundtrip_and_refuse_tampered_sha256() {
    use dotwork_runtime::schema::{skin::Capability, ScriptRole};

    let (mut packed, _) = bundle_from_module_dir(&glow_dir(), Some(&spices()), &BuildOptions::default(), Runners::new()).unwrap();
    let behavior_src = "var __dotworkBehavior = { onTick: function() {} };\n";
    let gpu_src = "var __dotworkGpuEngine = { update: function() { return 0; } };\n";

    let b_hash = packed.add_script(ScriptRole::Behavior, "behavior.js", behavior_src, Some("oxc-0.x".into()));
    let g_hash = packed.add_script(ScriptRole::GpuEngine, "engines/watercolor/engine.js", gpu_src, Some("oxc-0.x".into()));
    assert!(b_hash.starts_with("sha256:"));
    assert!(g_hash.starts_with("sha256:"));

    // Capabilities automatically include behavior-js and portable-gpu when those scripts are present.
    let caps = packed.bundle.required_capabilities().unwrap();
    assert!(caps.capabilities.contains(&Capability::BehaviorJs));
    assert!(caps.capabilities.contains(&Capability::PortableGpu));

    // ZIP round-trip preserves scripts & verifies SHA-256.
    let bytes = packed.to_zip().unwrap();
    let back = PackedBundle::from_zip(&bytes, ReadLimits::default()).unwrap();
    assert_eq!(back.scripts.get("behavior.js").map(String::as_str), Some(behavior_src));
    assert_eq!(back.scripts.get("engines/watercolor/engine.js").map(String::as_str), Some(gpu_src));
    assert_eq!(back.behavior_js.as_deref(), Some(behavior_src));

    // Tampering with script bytes without updating sha256 is refused loudly.
    let mut tampered = back;
    tampered.scripts.insert("behavior.js".into(), "var __dotworkBehavior = { evil: true };\n".into());
    let err = tampered.check().unwrap_err();
    assert!(err.to_string().contains("sha256"), "expected sha256 mismatch error, got: {err}");

    // Script ZIP output is deterministic regardless of insertion order.
    let (mut packed_rev, _) = bundle_from_module_dir(&glow_dir(), Some(&spices()), &BuildOptions::default(), Runners::new()).unwrap();
    packed_rev.add_script(ScriptRole::GpuEngine, "engines/watercolor/engine.js", gpu_src, Some("oxc-0.x".into()));
    packed_rev.add_script(ScriptRole::Behavior, "behavior.js", behavior_src, Some("oxc-0.x".into()));
    // Sort bundle.scripts for manifest equality and check deterministic ZIP script ordering.
    packed.bundle.scripts.sort_by(|a, b| a.entry.cmp(&b.entry));
    packed_rev.bundle.scripts.sort_by(|a, b| a.entry.cmp(&b.entry));
    assert_eq!(packed.to_zip().unwrap(), packed_rev.to_zip().unwrap());
}

#[test]
fn non_webframe_zip_rejects_undeclared_behavior_js_and_reads_inline_scripts() {
    use std::io::{Cursor, Write};
    use zip::write::SimpleFileOptions;
    use zip::ZipWriter;

    let (packed, _) = bundle_from_module_dir(&glow_dir(), Some(&spices()), &BuildOptions::default(), Runners::new()).unwrap();
    let base_zip = packed.to_zip().unwrap();

    // Inject an undeclared `behavior.js` entry into a non-WebFrame ZIP: `from_zip` MUST refuse it.
    let mut reader = zip::ZipArchive::new(Cursor::new(&base_zip)).unwrap();
    let mut out = Cursor::new(Vec::new());
    {
        let mut writer = ZipWriter::new(&mut out);
        for i in 0..reader.len() {
            let mut f = reader.by_index(i).unwrap();
            let mut data = Vec::new();
            std::io::Read::read_to_end(&mut f, &mut data).unwrap();
            writer.start_file(f.name(), SimpleFileOptions::default()).unwrap();
            writer.write_all(&data).unwrap();
        }
        writer.start_file("behavior.js", SimpleFileOptions::default()).unwrap();
        writer.write_all(b"var __dotworkBehavior = { sneaked: true };").unwrap();
        writer.finish().unwrap();
    }
    let err = PackedBundle::from_zip(&out.into_inner(), ReadLimits::default()).unwrap_err();
    assert!(
        err.to_string().contains("behavior.js") || err.to_string().contains("unexpected") || err.to_string().contains("extra"),
        "expected undeclared behavior.js refusal on non-WebFrame ZIP, got: {err}"
    );
}

#[test]
fn bundle_for_book_validates_shapes_and_declares_honest_backplate_capabilities() {
    // 1. Named 3D procedural shapes (`torus knot`, `galaxy`, etc.) export natively as `brushwork-gpu`.
    let supported_book: dotwork_brushwork::BookDocument = serde_json::from_value(json!({
        "name": "Supported Study",
        "entities": {
            "knot": {
                "brush": 0.5,
                "forms": {
                    "main": {
                        "painting": { "shape": "torus knot", "dots": 64 }
                    }
                }
            }
        },
        "scenes": [
            { "name": "Dawn", "holds": { "knot": { "at": [0.0, 0.0], "size": 0.5 } } }
        ]
    }))
    .unwrap();
    let packed = dotwork_compiler::export::build::bundle_for_book(
        &supported_book,
        "supported-knot",
        &BuildOptions::default(),
    )
    .expect("torus knot should export cleanly as brushwork-gpu");
    assert_eq!(packed.bundle.capabilities, Some(json!(["brushwork-gpu"])));

    // 2. Known JS-only procedural shapes (`curve`, `earth`) declare `brushwork-js` honestly so
    //    Web plays them while native players refuse; invalid/typo shapes still fail closed.
    let js_only_shape_book: dotwork_brushwork::BookDocument = serde_json::from_value(json!({
        "name": "Formula Study",
        "entities": {
            "formula": {
                "brush": 0.5,
                "forms": {
                    "main": {
                        "painting": { "shape": "curve", "dots": 64 }
                    }
                }
            }
        },
        "scenes": [
            { "name": "Dawn", "holds": { "formula": { "at": [0.0, 0.0], "size": 0.5 } } }
        ]
    }))
    .unwrap();
    let js_shape_packed = dotwork_compiler::export::build::bundle_for_book(
        &js_only_shape_book,
        "formula-curve",
        &BuildOptions::default(),
    )
    .expect("known JS-only shape should export honestly as brushwork-js");
    assert_eq!(js_shape_packed.bundle.capabilities, Some(json!(["brushwork-js"])));

    let invalid_shape_book: dotwork_brushwork::BookDocument = serde_json::from_value(json!({
        "name": "Typo Study",
        "entities": {
            "blob": {
                "brush": 0.5,
                "forms": { "main": { "painting": { "shape": "unknown_blob", "dots": 64 } } }
            }
        },
        "scenes": [
            { "name": "Dawn", "holds": { "blob": { "at": [0.0, 0.0], "size": 0.5 } } }
        ]
    }))
    .unwrap();
    let err = dotwork_compiler::export::build::bundle_for_book(
        &invalid_shape_book,
        "invalid-blob",
        &BuildOptions::default(),
    )
    .expect_err("bundle_for_book must fail closed on unknown/typo procedural shapes");
    assert!(
        err.to_string().contains("Unsupported procedural Brushwork shape"),
        "expected fail-closed Rust validation error, got: {err}"
    );

    // 2b. Legacy look presets (`watercolour`) and JS-only look flags (`framed: 1`) declare `brushwork-js`
    //     honestly (zero `Approximate` loophole!), while concrete native surface books export `brushwork-gpu`.
    let native_surface_book: dotwork_brushwork::BookDocument = serde_json::from_value(json!({
        "name": "Surface Study",
        "look": { "ground": [16, 20, 32], "paper": 0.4, "relief": 0.7, "bristle": 0.65, "glow": 0.5 },
        "entities": {
            "knot": {
                "brush": 0.5,
                "forms": { "main": { "painting": { "shape": "torus knot", "dots": 64 } } }
            }
        },
        "scenes": [
            { "name": "Dawn", "holds": { "knot": { "at": [0.0, 0.0], "size": 0.5 } } }
        ]
    }))
    .unwrap();
    let surface_packed = dotwork_compiler::export::build::bundle_for_book(
        &native_surface_book,
        "surface-knot",
        &BuildOptions::default(),
    )
    .expect("concrete native surface book exports as brushwork-gpu");
    assert_eq!(surface_packed.bundle.capabilities, Some(json!(["brushwork-gpu"])));

    for (name, look_val) in [
        ("watercolour-knot", json!("watercolour")),
        ("framed-knot", json!({ "framed": 1, "paper": 0.5 })),
    ] {
        let gapped_book: dotwork_brushwork::BookDocument = serde_json::from_value(json!({
            "name": name,
            "look": look_val,
            "entities": {
                "knot": {
                    "brush": 0.5,
                    "forms": { "main": { "painting": { "shape": "torus knot", "dots": 64 } } }
                }
            },
            "scenes": [
                { "name": "Dawn", "holds": { "knot": { "at": [0.0, 0.0], "size": 0.5 } } }
            ]
        }))
        .unwrap();
        let gapped_packed = dotwork_compiler::export::build::bundle_for_book(
            &gapped_book,
            name,
            &BuildOptions::default(),
        )
        .expect("gapped look book should export honestly as brushwork-js");
        assert_eq!(gapped_packed.bundle.capabilities, Some(json!(["brushwork-js"])), "{name}");
    }

    // 2c. Inline `hold.is` declares `brushwork-js` honestly.
    let inline_is_book: dotwork_brushwork::BookDocument = serde_json::from_value(json!({
        "name": "Inline Is Study",
        "entities": {},
        "scenes": [
            { "name": "Dawn", "holds": { "orb": { "is": { "shape": "ball", "dots": 32 }, "at": [0.0, 0.0], "size": 0.5 } } }
        ]
    }))
    .unwrap();
    let inline_is_packed = dotwork_compiler::export::build::bundle_for_book(
        &inline_is_book,
        "inline-is",
        &BuildOptions::default(),
    )
    .expect("inline hold.is book exports honestly as brushwork-js");
    assert_eq!(inline_is_packed.bundle.capabilities, Some(json!(["brushwork-js"])));

    // 3. Visible image-only Backplates without a painted hold declare `brushwork-js` honestly so
    //    native players show poster + capability diagnostic instead of silently dropping the plane.
    let image_only_plane_book: dotwork_brushwork::BookDocument = serde_json::from_value(json!({
        "name": "Image Plane Study",
        "entities": {
            "orb": {
                "brush": 0.5,
                "forms": { "main": { "painting": { "shape": "ball", "dots": 64 } } }
            }
        },
        "backplates": [
            { "id": "sky_jpg", "imageUrl": "data:image/png;base64,AAAA", "depth": 0.8, "size": 1.0 }
        ],
        "scenes": [
            { "name": "Dawn", "holds": { "orb": { "at": [0.0, 0.0], "size": 0.5 } } }
        ]
    }))
    .unwrap();
    let plane_packed = dotwork_compiler::export::build::bundle_for_book(
        &image_only_plane_book,
        "image-plane",
        &BuildOptions::default(),
    )
    .expect("image-only backplate book exports with honest brushwork-js capability");
    assert_eq!(plane_packed.bundle.capabilities, Some(json!(["brushwork-js"])));

    // 4. Missing/corrupt DWPT painting references MUST still fail export even when a JS-only
    //    procedural shape (`earth`) is also present in the same book!
    let mixed_missing_dwpt: dotwork_brushwork::BookDocument = serde_json::from_value(json!({
        "name": "Mixed Missing DWPT",
        "paintings": {
            "missing_hero": { "format": "dwpt/v1", "asset": "sha256:deadbeef" }
        },
        "entities": {
            "globe": {
                "forms": { "main": { "painting": { "shape": "earth", "dots": 32 } } }
            },
            "hero": {
                "forms": { "main": { "painting": "missing_hero" } }
            }
        },
        "scenes": [
            { "name": "Dawn", "holds": { "globe": { "at": [-0.3, 0.0], "size": 0.4 }, "hero": { "at": [0.3, 0.0], "size": 0.4 } } }
        ]
    }))
    .unwrap();
    let dwpt_err = dotwork_compiler::export::build::bundle_for_book(
        &mixed_missing_dwpt,
        "mixed-missing-dwpt",
        &BuildOptions::default(),
    )
    .expect_err("missing DWPT reference must fail export even alongside JS-only shapes");
    assert!(
        dwpt_err.to_string().contains("dwpt") || dwpt_err.to_string().contains("DWPT") || dwpt_err.to_string().contains("painting"),
        "expected explicit DWPT refusal, got: {dwpt_err}"
    );
}

#[test]
fn container_hardening_enforces_json_manifest_limit_and_script_invariants() {
    use dotwork_compiler::export::container::{Container, PackedBundle, ReadLimits};
    use dotwork_compiler::export::hash::content_hash;
    use dotwork_runtime::schema::{RuntimeClass, ScriptArtifact, ScriptRole};

    let book: dotwork_brushwork::BookDocument = serde_json::from_value(json!({
        "name": "Script Hardening",
        "entities": {
            "orb": { "forms": { "main": { "painting": { "shape": "ball", "dots": 16 } } } }
        },
        "scenes": [{ "name": "One", "holds": { "orb": { "at": [0.0, 0.0], "size": 0.5 } } }]
    }))
    .unwrap();
    let base = dotwork_compiler::export::build::bundle_for_book(&book, "script-hardening", &BuildOptions::default())
        .expect("base brushwork bundle");

    // 1. JSON manifest size limit enforced in from_json
    let json_text = base.to_json().expect("json");
    let tiny_limits = ReadLimits { max_manifest_bytes: 32, ..ReadLimits::default() };
    let over_err = PackedBundle::from_json(&json_text, None, tiny_limits)
        .expect_err("oversize JSON manifest must be rejected");
    assert!(over_err.to_string().contains("at most 32"), "got: {over_err}");

    // 2. Inline-only bundle.scripts (not duplicated in packed.scripts) round-trips cleanly via ZIP
    let mut inline_only = base.clone();
    let js_a = "export const a = 1;\n".to_string();
    let js_b = "export const b = 2;\n".to_string();
    inline_only.bundle.scripts = vec![
        ScriptArtifact {
            role: ScriptRole::Behavior,
            entry: "scripts/z.js".to_string(),
            sha256: content_hash(js_b.as_bytes()),
            bundler_version: None,
            source: Some(js_b.clone()),
            unknown: Default::default(),
        },
        ScriptArtifact {
            role: ScriptRole::Behavior,
            entry: "scripts/a.js".to_string(),
            sha256: content_hash(js_a.as_bytes()),
            bundler_version: None,
            source: Some(js_a.clone()),
            unknown: Default::default(),
        },
    ];
    let zip_bytes = inline_only.to_bytes(Container::Zip).expect("inline-only scripts zip");
    let roundtrip = PackedBundle::from_bytes(&zip_bytes, None, ReadLimits::default()).expect("zip roundtrip");
    assert_eq!(
        roundtrip.bundle.scripts.iter().map(|s| s.entry.as_str()).collect::<Vec<_>>(),
        vec!["scripts/a.js", "scripts/z.js"],
        "bundle.scripts must be canonically sorted"
    );
    assert_eq!(roundtrip.scripts.get("scripts/a.js").map(String::as_str), Some(js_a.as_str()));
    assert_eq!(roundtrip.scripts.get("scripts/z.js").map(String::as_str), Some(js_b.as_str()));

    // 3. Duplicate script entries rejected
    let mut dup = inline_only.clone();
    dup.bundle.scripts.push(dup.bundle.scripts[0].clone());
    assert!(dup.check().is_err(), "duplicate bundle.scripts entry must fail check()");

    // 4. Legacy unhashed behavior_js rejected on non-WebFrame bundles
    let mut bad_behavior = base.clone();
    bad_behavior.bundle.runtime_class = RuntimeClass::SandboxedGpu;
    bad_behavior.behavior_js = Some("console.log('unhashed');".to_string());
    assert!(bad_behavior.check().is_err(), "unhashed behavior_js on SandboxedGpu must fail check()");
}
