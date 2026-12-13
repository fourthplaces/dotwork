//! Offline end-to-end replay: the real `BrushworkCreativeEngine` (Generate, Autonomous, Full, one
//! candidate) and the real `vision::hero::peel_hero`, with model replies served from local files.
//!
//! ```text
//! RUSTC_WRAPPER='' cargo run -p dotwork-server --example replay_brushwork -- <input_dir> <output_dir>
//! ```
//!
//! Inputs: `Doodle.png`, `Hero.png`, `plan.json` (the `hero::validate_scene_plan` format) and one
//! cached edit `<role>_<index>.png` per planned layer (`sky_base_0.png`, `clouds_1.png`, ...).
//! No network or credentials. Any peel or candidate failure is fatal: no fallback is accepted.
//! Besides the loose outputs, writes the editable project `<output_dir>/The-Bend.dotproj`.

use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use dotwork_server::designer::{
    DesignerCapabilities, DesignerFuture, DesignerProvider, DesignerTurnInput, GenerateImageFuture,
    VisionImageInput, VisionJsonFuture,
};
use dotwork_server::exploration::{
    ArtifactRef, ArtifactRole, BrushworkCreativeEngine, CancellationSignal, CapImageFuture,
    CapInferenceFuture, CapVisionFuture, CreativeEngine, EngineEvent, ExecutionBudget,
    ExploreFidelity, ExploreIntent, ExploreRequest, ExploreSteering, HostCapabilities, InputKind,
    InputRef, InteractionMode, VisionGuarantees,
};
use dotwork_server::vision::hero::{peel_hero, validate_scene_plan, HeroScenePlan};
use dotwork_server::vision::{VisionOp, VisionResult};
use dotwork_server::{DotprojArchive, PcEntrypoint};
use image::{DynamicImage, ImageFormat};
use serde_json::Value;
use sha2::{Digest, Sha256};

const INTENT: &str = "Illustrated late summer: a red sailboat on a river";

fn read(path: &Path) -> Result<Vec<u8>, String> {
    fs::read(path).map_err(|e| format!("read {}: {e}", path.display()))
}

fn write(path: &Path, bytes: &[u8]) -> Result<(), String> {
    fs::write(path, bytes).map_err(|e| format!("write {}: {e}", path.display()))
}

fn b64(bytes: &[u8]) -> String {
    use base64::Engine as _;
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

fn decode(bytes: &[u8], what: &str) -> Result<DynamicImage, String> {
    image::load_from_memory(bytes).map_err(|e| format!("decode {what}: {e}"))
}

/// Serves the director plan and every raster edit from the input directory.
struct CachedDesigner {
    dir: PathBuf,
    plan: Value,
    hero: image::RgbImage,
}

impl CachedDesigner {
    /// The one reference of every call must carry exactly the Hero's pixels.
    fn check_reference(&self, refs: &[VisionImageInput]) -> Result<(), String> {
        use base64::Engine as _;
        let [reference] = refs else {
            return Err(format!(
                "expected only the Hero reference, got {}",
                refs.len()
            ));
        };
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(&reference.data_base64)
            .map_err(|e| format!("reference base64: {e}"))?;
        if decode(&bytes, "reference")?.to_rgb8() != self.hero {
            return Err("reference pixels differ from Hero.png".to_string());
        }
        Ok(())
    }

    /// Cached edit for the `[layer <id>]` prompt, rescaled to Hero dimensions when the aspect
    /// ratio is within the peel's own 6% tolerance.
    fn cached_edit(&self, prompt: &str) -> Result<Vec<u8>, String> {
        let id = prompt
            .strip_prefix("[layer ")
            .and_then(|rest| rest.split_once(']'))
            .map(|(id, _)| id)
            .ok_or("edit prompt carries no [layer <id>] tag")?;
        let bytes = read(&self.dir.join(format!("{id}.png")))?;
        let img = decode(&bytes, id)?;
        let (w, h) = self.hero.dimensions();
        if (img.width(), img.height()) == (w, h) {
            return Ok(bytes);
        }
        let hero_aspect = f64::from(w) / f64::from(h);
        let aspect = f64::from(img.width()) / f64::from(img.height().max(1));
        if ((aspect - hero_aspect) / hero_aspect).abs() > 0.06 {
            return Err(format!(
                "{id}.png is {}x{}, aspect does not match Hero {w}x{h}",
                img.width(),
                img.height()
            ));
        }
        let base = id.starts_with("sky_base_");
        // Put real alpha onto the chroma key before resampling so hidden RGB cannot fringe.
        let img = if !base && img.color().has_alpha() {
            let rgba = img.to_rgba8();
            DynamicImage::ImageRgb8(image::RgbImage::from_fn(
                rgba.width(),
                rgba.height(),
                |x, y| {
                    let p = rgba.get_pixel(x, y);
                    let a = u16::from(p[3]);
                    let mix =
                        |c: u8, key: u16| ((u16::from(c) * a + key * (255 - a) + 127) / 255) as u8;
                    image::Rgb([mix(p[0], 255), mix(p[1], 0), mix(p[2], 255)])
                },
            ))
        } else {
            img
        };
        let filter = if base {
            image::imageops::FilterType::CatmullRom
        } else {
            image::imageops::FilterType::Triangle
        };
        let mut out = Vec::new();
        img.resize_exact(w, h, filter)
            .write_to(&mut Cursor::new(&mut out), ImageFormat::Png)
            .map_err(|e| format!("encode resized {id}: {e}"))?;
        Ok(out)
    }
}

impl DesignerProvider for CachedDesigner {
    fn capabilities(&self) -> DesignerCapabilities {
        DesignerCapabilities {
            ready: true,
            provider: "cached-replay".to_string(),
            model: "cached".to_string(),
            ..DesignerCapabilities::default()
        }
    }

    fn turn<'a>(&'a self, _input: &'a DesignerTurnInput) -> DesignerFuture<'a> {
        Box::pin(async { Err("replay has no chat turns".to_string()) })
    }

    fn vision_json<'a>(
        &'a self,
        _system_prompt: &'a str,
        _user_prompt: &'a str,
        images: &'a [VisionImageInput],
    ) -> VisionJsonFuture<'a> {
        Box::pin(async move {
            self.check_reference(images)?;
            Ok(self.plan.clone())
        })
    }

    fn edit_image<'a>(
        &'a self,
        prompt: &'a str,
        reference_images: &'a [VisionImageInput],
    ) -> GenerateImageFuture<'a> {
        Box::pin(async move {
            self.check_reference(reference_images)?;
            self.cached_edit(prompt)
        })
    }
}

/// Every `url` / `imageUrl` string in the book must name an embedded project asset.
fn check_book_refs(value: &Value, assets: &BTreeMap<String, Vec<u8>>) -> Result<(), String> {
    match value {
        Value::Object(map) => {
            for (key, v) in map {
                match v.as_str() {
                    Some(url) if key == "url" || key == "imageUrl" => check_asset_ref(url, assets)?,
                    _ => check_book_refs(v, assets)?,
                }
            }
        }
        Value::Array(items) => {
            for v in items {
                check_book_refs(v, assets)?;
            }
        }
        _ => {}
    }
    Ok(())
}

fn check_asset_ref(url: &str, assets: &BTreeMap<String, Vec<u8>>) -> Result<(), String> {
    match url.strip_prefix("assets/") {
        Some(rel) if assets.contains_key(rel) => Ok(()),
        _ => Err(format!("project reference {url} has no embedded asset")),
    }
}

/// Write the editable `The-Bend.dotproj` (same layout as a promoted candidate, with the compiled
/// bundle as its design rather than a second copy under `assets/`) and check it reads back.
fn write_project(
    path: &Path,
    preview_png: &[u8],
    bundle: Vec<u8>,
    pc_files: BTreeMap<String, String>,
    assets: BTreeMap<String, Vec<u8>>,
    private_dirs: &[String],
) -> Result<(), String> {
    let book_bytes = assets.get("book.json").ok_or("project has no book.json")?;
    let book: Value =
        serde_json::from_slice(book_bytes).map_err(|e| format!("parse book.json: {e}"))?;
    check_book_refs(&book, &assets)?;
    for source in pc_files.values() {
        for tail in source.split("imageUrl: \"").skip(1) {
            check_asset_ref(tail.split('"').next().unwrap_or(""), &assets)?;
        }
    }

    let mut project = DotprojArchive::new("the-bend", "The Bend");
    project.manifest.engine = Some("brushwork".to_string());
    project.preview_png = Some(preview_png.to_vec());
    project.add_design("brushwork", "The Bend", bundle, None);
    for (id, file, target, label, active) in [
        (
            "brushwork",
            "brushwork.pc",
            "dotwork/brushwork",
            "The Bend",
            true,
        ),
        ("theme", "theme.pc", "any", "Theme", false),
    ] {
        if !pc_files.contains_key(file) {
            return Err(format!("candidate has no {file}"));
        }
        project.manifest.pc_entries.push(PcEntrypoint {
            id: id.to_string(),
            path: file.to_string(),
            target: target.to_string(),
            label: label.to_string(),
            active,
        });
    }
    project.pc_files = pc_files;
    project.assets = assets;

    let manifest = serde_json::to_string(&project.manifest).map_err(|e| e.to_string())?;
    let book_text = String::from_utf8_lossy(&project.assets["book.json"]);
    let texts = project
        .pc_files
        .values()
        .map(String::as_str)
        .chain([manifest.as_str(), &*book_text]);
    for text in texts {
        if private_dirs.iter().any(|dir| text.contains(dir.as_str())) {
            return Err("project text contains a local directory path".to_string());
        }
    }

    project.write_file(path)?;
    let back = DotprojArchive::from_bytes(&read(path)?)?;
    if back.manifest != project.manifest
        || back.preview_png != project.preview_png
        || back.design_bundles != project.design_bundles
        || back.pc_files != project.pc_files
        || back.assets != project.assets
    {
        return Err("The-Bend.dotproj did not round-trip".to_string());
    }
    Ok(())
}

/// In-memory exploration host. It records the peel outcome because the engine would otherwise
/// swallow a peel error and fall back.
struct ReplayHost {
    designer: CachedDesigner,
    hero_png: Vec<u8>,
    doodle_b64: String,
    /// Set once `generate_image` receives exactly the Doodle; the engine swallows its errors.
    doodle_seen: Mutex<bool>,
    artifacts: Mutex<HashMap<String, (String, Vec<u8>)>>,
    events: Mutex<Vec<EngineEvent>>,
    peel: Mutex<Option<Result<VisionResult, String>>>,
}

impl HostCapabilities for ReplayHost {
    fn read_artifact(&self, digest: &str) -> Result<(String, Vec<u8>), String> {
        self.artifacts
            .lock()
            .map_err(|e| e.to_string())?
            .get(digest)
            .cloned()
            .ok_or_else(|| format!("missing artifact {digest}"))
    }

    fn write_artifact(
        &self,
        bytes: &[u8],
        _filename: &str,
        media_type: &str,
        role: ArtifactRole,
        format: &str,
        format_version: u32,
        requires: Vec<String>,
    ) -> Result<ArtifactRef, String> {
        let digest = format!("{:x}", Sha256::digest(bytes));
        self.artifacts
            .lock()
            .map_err(|e| e.to_string())?
            .insert(digest.clone(), (media_type.to_string(), bytes.to_vec()));
        Ok(ArtifactRef {
            digest,
            media_type: media_type.to_string(),
            byte_length: bytes.len(),
            role,
            format: format.to_string(),
            format_version,
            requires,
        })
    }

    fn has_inference(&self) -> bool {
        false
    }

    fn inference_json<'a>(
        &'a self,
        _system_prompt: &'a str,
        _user_prompt: &'a str,
        _images: &'a [VisionImageInput],
    ) -> CapInferenceFuture<'a> {
        Box::pin(async { Err("offline replay".to_string()) })
    }

    fn has_image_generation(&self) -> bool {
        true
    }

    fn generate_image<'a>(
        &'a self,
        _prompt: &'a str,
        reference_images: &'a [VisionImageInput],
    ) -> CapImageFuture<'a> {
        Box::pin(async move {
            match reference_images {
                [r] if r.mime_type == "image/png" && r.data_base64 == self.doodle_b64 => {
                    *self.doodle_seen.lock().map_err(|e| e.to_string())? = true;
                    Ok(self.hero_png.clone())
                }
                _ => Err("generate_image reference is not exactly Doodle.png".to_string()),
            }
        })
    }

    fn vision_guarantees(&self) -> VisionGuarantees {
        // No blind-vision capability: there is nothing to fall back to.
        VisionGuarantees::default()
    }

    fn run_vision<'a>(&'a self, _op: VisionOp, _image_bytes: &'a [u8]) -> CapVisionFuture<'a> {
        Box::pin(async { Err("blind vision fallback is disabled in replay".to_string()) })
    }

    fn peel_hero<'a>(
        &'a self,
        image_bytes: &'a [u8],
        max_concurrency: usize,
    ) -> CapVisionFuture<'a> {
        Box::pin(async move {
            let result = peel_hero(&self.designer, image_bytes, max_concurrency).await;
            *self.peel.lock().map_err(|e| e.to_string())? = Some(result.clone());
            result
        })
    }

    fn validate_pc_draft(
        &self,
        pc_files: &BTreeMap<String, String>,
    ) -> Result<Vec<String>, String> {
        Ok(pc_files
            .iter()
            .filter_map(|(path, src)| {
                paperclip::parse_document(src, path)
                    .err()
                    .map(|e| format!("{path}: {e}"))
            })
            .collect())
    }

    fn cancellation(&self) -> CancellationSignal {
        CancellationSignal::new()
    }

    fn budget(&self) -> ExecutionBudget {
        ExecutionBudget {
            max_concurrency: 4,
            deadline_ms: 0, // no deadline: debug builds key and compile slowly
        }
    }

    fn emit(&self, event: EngineEvent) {
        if let EngineEvent::Progress { label, detail, .. } = &event {
            println!("{label} {}", detail.as_deref().unwrap_or(""));
        }
        if let Ok(mut events) = self.events.lock() {
            events.push(event);
        }
    }
}

async fn replay(input: &Path, output: &Path) -> Result<(), String> {
    fs::create_dir_all(output).map_err(|e| format!("create {}: {e}", output.display()))?;
    let canonical = |p: &Path| {
        p.canonicalize()
            .map_err(|e| format!("{}: {e}", p.display()))
    };
    if canonical(input)? == canonical(output)? {
        return Err(
            "output_dir must differ from input_dir (cached edits would be overwritten)".into(),
        );
    }

    let doodle = read(&input.join("Doodle.png"))?;
    decode(&doodle, "Doodle.png")?;
    let hero_png = read(&input.join("Hero.png"))?;
    let hero = decode(&hero_png, "Hero.png")?.to_rgb8();
    let (width, height) = hero.dimensions();
    let plan_bytes = read(&input.join("plan.json"))?;
    let plan: Value =
        serde_json::from_slice(&plan_bytes).map_err(|e| format!("parse plan.json: {e}"))?;
    let scene: HeroScenePlan = validate_scene_plan(&plan).map_err(|e| format!("plan.json: {e}"))?;
    if scene.layers.len() < 2 {
        return Err("plan.json needs at least 2 layers for a multiplane candidate".into());
    }
    let ids: Vec<String> = (0..scene.layers.len()).map(|i| scene.layer_id(i)).collect();
    let missing: Vec<String> = ids
        .iter()
        .map(|id| format!("{id}.png"))
        .filter(|name| !input.join(name).is_file())
        .collect();
    if !missing.is_empty() {
        return Err(format!("missing cached edits: {}", missing.join(", ")));
    }

    let host = ReplayHost {
        designer: CachedDesigner {
            dir: input.to_path_buf(),
            plan,
            hero,
        },
        hero_png: hero_png.clone(),
        doodle_b64: b64(&doodle),
        doodle_seen: Mutex::new(false),
        artifacts: Mutex::new(HashMap::new()),
        events: Mutex::new(Vec::new()),
        peel: Mutex::new(None),
    };
    let doodle_ref = host.write_artifact(
        &doodle,
        "Doodle.png",
        "image/png",
        ArtifactRole::Source,
        "image.doodle.v1",
        1,
        vec![],
    )?;
    let request = ExploreRequest {
        inputs: vec![InputRef {
            kind: InputKind::Doodle,
            digest: Some(doodle_ref.digest),
            media_type: Some("image/png".to_string()),
            label: None,
            text: None,
            candidate_id: None,
            candidate_revision: None,
            metadata: None,
        }],
        base: None,
        instruction: Some(INTENT.to_string()),
        turn_history: vec![],
        taste: None,
        count: 1,
        nonce: "replay".to_string(),
        intent: ExploreIntent::Generate,
        fidelity: ExploreFidelity::Full,
        interaction_mode: InteractionMode::Autonomous,
        steering: ExploreSteering::default(),
        controls: BTreeMap::new(),
        output_profiles: vec!["dotwork.brushwork.gpu.v1".to_string()],
        interpretation_override: None,
        clarifier_answers: BTreeMap::new(),
        target_slot: None,
        base_pc_files: BTreeMap::new(),
    };
    BrushworkCreativeEngine::new()
        .explore(&request, &host)
        .await
        .map_err(|e| format!("explore: {e}"))?;

    if !*host.doodle_seen.lock().map_err(|e| e.to_string())? {
        return Err("generate_image did not receive exactly Doodle.png".to_string());
    }

    let peeled = host
        .peel
        .lock()
        .map_err(|e| e.to_string())?
        .take()
        .ok_or("the engine never called peel_hero")?
        .map_err(|e| format!("peel: {e}"))?;
    let peeled_ids: Vec<&str> = peeled.layers.iter().map(|l| l.id.as_str()).collect();
    if peeled_ids != ids {
        return Err(format!(
            "peeled layers {peeled_ids:?} differ from the plan {ids:?}"
        ));
    }

    let events = std::mem::take(&mut *host.events.lock().map_err(|e| e.to_string())?);
    let mut found = None;
    for event in events {
        match event {
            EngineEvent::Failed { code, message, .. } => return Err(format!("{code}: {message}")),
            EngineEvent::Candidate {
                candidate,
                doc_patch: Some(patch),
                ..
            } => found = Some((candidate, patch)),
            _ => {}
        }
    }
    let (candidate, patch) = found.ok_or("the engine emitted no candidate")?;

    let asset = |name: &str| -> Result<Vec<u8>, String> {
        let digest = patch
            .asset_digests
            .get(name)
            .ok_or_else(|| format!("candidate has no {name} asset"))?;
        Ok(host.read_artifact(digest)?.1)
    };
    if asset("study.png")? != hero_png {
        return Err("candidate study is not Hero.png (local study fallback was used)".into());
    }
    for layer in &peeled.layers {
        let img = decode(&layer.bytes, &layer.id)?;
        if !img.color().has_alpha() || (img.width(), img.height()) != (width, height) {
            return Err(format!(
                "{}: peel output is not {width}x{height} RGBA",
                layer.id
            ));
        }
        if asset(&format!("layers/{}.png", layer.id))? != layer.bytes {
            return Err(format!(
                "{}: candidate layer differs from the peel output",
                layer.id
            ));
        }
    }
    let book = asset("book.json")?;
    let bundle = asset("brushwork.dotwork")?;
    if !patch.pc_files.contains_key("brushwork.pc") {
        return Err("candidate has no brushwork.pc".into());
    }

    for layer in &peeled.layers {
        write(&output.join(format!("{}.png", layer.id)), &layer.bytes)?;
    }
    write(&output.join("plan.json"), &plan_bytes)?;
    write(&output.join("book.json"), &book)?;
    write(&output.join("brushwork.dotwork"), &bundle)?;
    for (name, source) in &patch.pc_files {
        write(&output.join(name), source.as_bytes())?;
    }
    let mut assets = BTreeMap::from([("book.json".to_string(), book)]);
    for name in patch
        .asset_digests
        .keys()
        .filter(|n| n.starts_with("layers/"))
    {
        assets.insert(name.clone(), asset(name)?);
    }
    let mut private_dirs = vec!["/Users/".to_string(), "/home/".to_string()];
    for dir in [input, output] {
        private_dirs.push(canonical(dir)?.display().to_string());
    }
    write_project(
        &output.join("The-Bend.dotproj"),
        &hero_png,
        bundle,
        patch.pc_files,
        assets,
        &private_dirs,
    )?;
    println!(
        "OK: {} -> {} ({width}x{height}, {} peeled layers)",
        candidate.label,
        output.display(),
        peeled.layers.len()
    );
    Ok(())
}

#[tokio::main]
async fn main() -> std::process::ExitCode {
    let args: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();
    let [input, output] = args.as_slice() else {
        eprintln!("usage: replay_brushwork <input_dir> <output_dir>");
        return std::process::ExitCode::from(2);
    };
    match replay(input, output).await {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("replay_brushwork failed: {e}");
            std::process::ExitCode::FAILURE
        }
    }
}
