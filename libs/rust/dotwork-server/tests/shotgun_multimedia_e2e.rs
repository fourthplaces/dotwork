//! Kitchen-Sink End-to-End Pressure Tests for Universal Mixed-Media Shotgun.
//!
//! Throws the entire Dotwork multimedia matrix at Shotgun to prove:
//! 1. **Mixed-Media Multi-Target Parallel Wave (`html` + `custom/lottie` + `custom/liquid-glass` + `custom/marker`):**
//!    - Single NDJSON wave creates 3 child engine `.pc` files + 2 parent HTML cards mounting them.
//!    - Works both in parallel (`max_workers=4`) AND single-worker (`max_workers=1`, proving
//!      mathematically zero deadlock even when parent finishes streaming before child commits!).
//!    - Preserves Tailwind sizing classes (`class="w-48 h-48 rounded-2xl"`) on mounted components.
//!    - Auto-wires `import "./hero_lottie.pc"`, `import "./glass_orb.pc"`, `import "./callout_marker.pc"`
//!      with ZERO manual `spec.imports`.
//!    - `compile_pc_engine("app.pc")` compiles with 0 errors and populates `mountedArtifacts` for all 3 engines!
//! 2. **Cross-Platform Native & Custom Engine Waves (`swiftui` -> Swift 6, `compose` -> Kotlin,
//!    `dotwork/skin` -> GPU Skin, `custom/ferro-synth` -> Ferrofluid WebGL2).**
//! 3. **Interactive-Pipeline Engine Respect (`dotwork/brushwork` + custom `intakeQuestions` schema):**
//!    - Studio Chat NEVER hijacks interactive-pipeline sessions into text-only Shotgun.
//!    - Mixed-media Shotgun separates declarative mountable targets from interactive-pipeline engines
//!      and never lets a fast worker fake raw `.pc` for an interactive-pipeline target.
//! 4. **Resilience & Multi-File Cancellation Cleanup:**
//!    - A failing child engine slice NEVER deadlocks waiting parent slices.
//!    - Dropping/cancelling a multi-file wave mid-stream immediately cleans up ghost/streaming previews
//!      across EVERY file (`app.pc` + sibling `.pc` files) with zero orphaned buffers.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

use dotwork_server::designer::{
    DesignerCapabilities, DesignerFuture, DesignerProvider, DesignerTurnInput, DesignerTurnOutput,
    TokenDeltaCallback, VisionImageInput, VisionTextFuture,
};
use dotwork_server::{AutoVisionProvider, OpenSessionInput, SessionStore, ShotgunRequest};
use parking_lot::Mutex;
use serde_json::Value;

const LOTTIE_SCHEMA: &str =
    include_str!("../../../../examples/paperclip/engines/lottie/schema.json");
const LIQUID_GLASS_SCHEMA: &str =
    include_str!("../../../../examples/paperclip/engines/liquid-glass/schema.json");
const MARKER_SCHEMA: &str = include_str!("../../../../engines/marker/schema.json");
const FERRO_SYNTH_SCHEMA: &str =
    include_str!("../../../../examples/paperclip/engines/ferro-synth/schema.json");

const CUSTOM_3D_INTAKE_SCHEMA: &str = r#"{
  "id": "custom/scene-3d-intake",
  "label": "Interactive 3D Studio",
  "description": "PBR 3D asset generator with interactive style interview.",
  "runtime": "web-dom",
  "mountable": true,
  "elements": [{ "tag": "Scene3D", "allowedArgs": ["preset"] }],
  "pipeline": {
    "intakeQuestions": [
      { "id": "material", "prompt": "What material finish do you want?" }
    ],
    "stages": [
      { "id": "interview", "label": "Style Interview" },
      { "id": "render", "label": "Generating 3D Asset", "hostCapability": "ai_image" }
    ]
  }
}"#;

#[derive(Clone)]
struct RecordedWorkerCall {
    system: String,
    user: String,
}

struct KitchenSinkDesigner {
    architect_reply: Arc<Mutex<String>>,
    worker_replies: Arc<Mutex<BTreeMap<String, Result<String, String>>>>,
    worker_delays_ms: Arc<Mutex<BTreeMap<String, u64>>>,
    architect_calls: Arc<AtomicUsize>,
    worker_calls: Arc<AtomicUsize>,
    seen_architect_sys: Arc<Mutex<Vec<String>>>,
    seen_architect_user: Arc<Mutex<Vec<String>>>,
    seen_workers: Arc<Mutex<Vec<RecordedWorkerCall>>>,
}

impl KitchenSinkDesigner {
    fn new(
        architect_reply: impl Into<String>,
        worker_replies: BTreeMap<String, Result<String, String>>,
        worker_delays_ms: BTreeMap<String, u64>,
    ) -> Self {
        Self {
            architect_reply: Arc::new(Mutex::new(architect_reply.into())),
            worker_replies: Arc::new(Mutex::new(worker_replies)),
            worker_delays_ms: Arc::new(Mutex::new(worker_delays_ms)),
            architect_calls: Arc::new(AtomicUsize::new(0)),
            worker_calls: Arc::new(AtomicUsize::new(0)),
            seen_architect_sys: Arc::new(Mutex::new(Vec::new())),
            seen_architect_user: Arc::new(Mutex::new(Vec::new())),
            seen_workers: Arc::new(Mutex::new(Vec::new())),
        }
    }
}

impl DesignerProvider for KitchenSinkDesigner {
    fn capabilities(&self) -> DesignerCapabilities {
        DesignerCapabilities {
            ready: true,
            provider: "mock-kitchen-sink".into(),
            model: "gemini-2.5-pro-mock".into(),
            has_gemini: true,
            has_anthropic: false,
            ..Default::default()
        }
    }

    fn fast_model(&self) -> String {
        "gemini-2.5-flash-lite-mock".into()
    }

    fn turn<'a>(&'a self, _input: &'a DesignerTurnInput) -> DesignerFuture<'a> {
        Box::pin(async {
            Ok(DesignerTurnOutput {
                provider: "mock".into(),
                model: "mock".into(),
                reply: "ok".into(),
                patch: Default::default(),
            })
        })
    }

    fn vision_text_stream<'a>(
        &'a self,
        system: &'a str,
        user: &'a str,
        _images: &'a [VisionImageInput],
        on_delta: TokenDeltaCallback,
    ) -> VisionTextFuture<'a> {
        self.architect_calls.fetch_add(1, Ordering::SeqCst);
        self.seen_architect_sys.lock().push(system.to_string());
        self.seen_architect_user.lock().push(user.to_string());
        let reply = self.architect_reply.lock().clone();
        Box::pin(async move {
            for line in reply.lines() {
                on_delta(line);
                on_delta("\n");
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
            Ok(reply)
        })
    }

    fn fast_text_stream<'a>(
        &'a self,
        system: &'a str,
        user: &'a str,
        on_delta: TokenDeltaCallback,
    ) -> VisionTextFuture<'a> {
        self.worker_calls.fetch_add(1, Ordering::SeqCst);
        self.seen_workers.lock().push(RecordedWorkerCall {
            system: system.to_string(),
            user: user.to_string(),
        });
        let comp_name = user
            .split('`')
            .nth(1)
            .unwrap_or("Unknown")
            .to_string();
        let delay = self
            .worker_delays_ms
            .lock()
            .get(&comp_name)
            .copied()
            .unwrap_or(5);
        let reply = self
            .worker_replies
            .lock()
            .get(&comp_name)
            .cloned()
            .unwrap_or_else(|| Ok(format!("<section class=\"p-4\"><h3>{comp_name}</h3></section>")));

        Box::pin(async move {
            tokio::time::sleep(Duration::from_millis(delay)).await;
            match reply {
                Ok(text) => {
                    for chunk in text.as_bytes().chunks(48) {
                        on_delta(&String::from_utf8_lossy(chunk));
                        tokio::time::sleep(Duration::from_millis(2)).await;
                    }
                    Ok(text)
                }
                Err(err) => Err(err),
            }
        })
    }
}

fn mixed_media_wave_fixture() -> (
    String,
    BTreeMap<String, Result<String, String>>,
    BTreeMap<String, u64>,
) {
    let arch = concat!(
        r##"{"kind":"tokens","summary":"Mixed-media showcase","themeTokens":{"surface":"#faf7f2","ink":"#171412","accent":"#d94e2a"}}"##,
        "\n",
        r#"{"kind":"slice","name":"HeroLottie","target":"custom/lottie","file":"hero_lottie.pc","role":"Lottie hero","frame":[40,40,320,320],"brief":"Rocket launch Lottie"}"#,
        "\n",
        r#"{"kind":"slice","name":"GlassOrb","target":"custom/liquid-glass","file":"glass_orb.pc","role":"Glass orb","frame":[40,40,240,240],"brief":"Refractive liquid glass surface"}"#,
        "\n",
        r#"{"kind":"slice","name":"EditorialCallout","target":"custom/marker","file":"callout_marker.pc","role":"Marker note","frame":[40,40,320,140],"brief":"Hand-drawn marker underline"}"#,
        "\n",
        r#"{"kind":"slice","name":"HeroShowcaseCard","role":"Hero card","frame":[40,40,480,320],"brief":"Hero card mounting HeroLottie and GlassOrb"}"#,
        "\n",
        r#"{"kind":"slice","name":"NotesCard","role":"Notes card","frame":[40,40,420,240],"brief":"Notes card mounting EditorialCallout"}"#,
        "\n"
    )
    .to_string();

    let mut replies = BTreeMap::new();
    replies.insert(
        "HeroLottie".into(),
        Ok(r#"public component HeroLottie {
  render Lottie stage(src: "rocket-launch", playing: true, loopMode: "loop")
}"#
        .into()),
    );
    replies.insert(
        "GlassOrb".into(),
        Ok(r#"public component GlassOrb {
  render Surface orb(viscosity: 0.45, refraction: 0.62, edgeGlow: 0.8)
}"#
        .into()),
    );
    replies.insert(
        "EditorialCallout".into(),
        Ok(r##"public component EditorialCallout {
  render Stage root(animate: true) {
    Mark emphasis(text: "Ship faster", variant: "underline", color: "#b65a18")
  }
}"##
        .into()),
    );
    replies.insert(
        "HeroShowcaseCard".into(),
        Ok(r#"<section class="flex flex-col gap-4 p-6 rounded-2xl bg-[#faf7f2] text-[#171412]">
  <div class="flex items-center gap-4">
    <HeroLottie class="w-48 h-48 rounded-2xl" />
    <GlassOrb class="w-32 h-32 rounded-full" />
  </div>
  <h2 class="text-xl font-semibold">Mixed-Media Showcase</h2>
</section>"#
            .into()),
    );
    replies.insert(
        "NotesCard".into(),
        Ok(r#"<article class="flex flex-col gap-3 p-6 rounded-2xl bg-[#faf7f2]">
  <h3 class="text-base font-medium">Editorial Callout</h3>
  <EditorialCallout class="w-64 h-24" />
</article>"#
            .into()),
    );

    // Deliberately make child HeroLottie slower (70ms) than parent HeroShowcaseCard (5ms) so we
    // prove parent streams in parallel, waits cleanly on `watch`, and STILL mounts cleanly!
    let mut delays = BTreeMap::new();
    delays.insert("HeroLottie".into(), 70);
    delays.insert("GlassOrb".into(), 45);
    delays.insert("EditorialCallout".into(), 30);
    delays.insert("HeroShowcaseCard".into(), 5);
    delays.insert("NotesCard".into(), 5);

    (arch, replies, delays)
}

#[tokio::test]
async fn kitchen_sink_01_mixed_media_html_wave_mounts_lottie_liquid_glass_marker_parallel_and_single_worker() {
    for max_workers in [4usize, 1usize] {
        let (arch, replies, delays) = mixed_media_wave_fixture();
        let designer = Arc::new(KitchenSinkDesigner::new(arch, replies, delays));
        let store = SessionStore::new(designer.clone(), AutoVisionProvider::from_env(), false);
        let (sid, _, _) = store
            .open_session(OpenSessionInput {
                title: Some(format!("Mixed Media Wave (w={max_workers})")),
                engine: Some("html".into()),
                ..OpenSessionInput::default()
            })
            .expect("open html session");

        store
            .write_engine_file(&sid, "lottie/schema.json", LOTTIE_SCHEMA)
            .expect("install lottie");
        store
            .write_engine_file(&sid, "liquid-glass/schema.json", LIQUID_GLASS_SCHEMA)
            .expect("install liquid-glass");
        store
            .write_engine_file(&sid, "marker/schema.json", MARKER_SCHEMA)
            .expect("install marker");

        let outcome = tokio::time::timeout(
            Duration::from_secs(10),
            store.run_shotgun(
                &sid,
                ShotgunRequest {
                    prompt: "Build a mixed-media showcase with Lottie hero, Liquid Glass orb, and Marker callout".into(),
                    max_workers: Some(max_workers),
                    ..ShotgunRequest::default()
                },
            ),
        )
        .await
        .expect("Shotgun wave must NEVER deadlock (even with max_workers=1)!")
        .expect("run_shotgun mixed media");

        assert_eq!(
            outcome.committed_components.len(),
            5,
            "All 5 slices (3 child engines + 2 parent cards) must commit (w={max_workers}): {:?}",
            outcome.slices
        );
        assert!(
            outcome.slices.iter().all(|s| s.status == "committed"),
            "Every slice must commit cleanly: {:?}",
            outcome.slices
        );

        // Verify per-target KV-cached prompts:
        // - Both HTML parent workers got byte-identical system prompts!
        // - Child engine workers got their exact TargetSchema (`Lottie(`, `Surface(`, `Stage(`)!
        let workers = designer.seen_workers.lock().clone();
        let html_sys: Vec<&str> = workers
            .iter()
            .filter(|w| w.user.contains("HeroShowcaseCard") || w.user.contains("NotesCard"))
            .map(|w| w.system.as_str())
            .collect();
        assert_eq!(html_sys.len(), 2);
        assert_eq!(
            html_sys[0], html_sys[1],
            "Parent HTML workers must share byte-identical KV-cached system prompts"
        );
        let lottie_worker = workers
            .iter()
            .find(|w| w.user.contains("HeroLottie"))
            .expect("HeroLottie worker");
        assert!(
            lottie_worker.system.contains("target") && lottie_worker.system.contains("Lottie(") && lottie_worker.system.contains("rocket-launch"),
            "Child custom/lottie worker must receive Lottie schema: {}",
            lottie_worker.system
        );
        let glass_worker = workers
            .iter()
            .find(|w| w.user.contains("GlassOrb"))
            .expect("GlassOrb worker");
        assert!(
            glass_worker.system.contains("custom/liquid-glass") && glass_worker.system.contains("Surface("),
            "Child custom/liquid-glass worker must receive Liquid Glass schema"
        );

        // Verify child files were written with their real targets
        assert!(store.read_pc_file(&sid, "hero_lottie.pc").unwrap().unwrap().contains("target custom/lottie"));
        assert!(store.read_pc_file(&sid, "glass_orb.pc").unwrap().unwrap().contains("target custom/liquid-glass"));
        assert!(store.read_pc_file(&sid, "callout_marker.pc").unwrap().unwrap().contains("target custom/marker"));

        // Verify app.pc auto-wired ALL 3 child imports AND preserved Tailwind sizing (`w-48 h-48` -> `192px`)!
        let app_pc = store.read_pc_file(&sid, "app.pc").unwrap().unwrap();
        assert!(app_pc.contains("./hero_lottie.pc"), "app.pc missing hero_lottie import:\n{app_pc}");
        assert!(app_pc.contains("./glass_orb.pc"), "app.pc missing glass_orb import:\n{app_pc}");
        assert!(app_pc.contains("./callout_marker.pc"), "app.pc missing callout_marker import:\n{app_pc}");
        assert!(
            app_pc.contains("192px") && app_pc.contains("128px"),
            "Mounted <HeroLottie class=\"w-48 h-48\" /> and <GlassOrb class=\"w-32 h-32\" /> must preserve Tailwind sizing:\n{app_pc}"
        );

        // Compile app.pc through the REAL engine compiler: 0 errors + ALL 3 mountedArtifacts!
        let compiled = store.compile_pc_engine(&sid, "app.pc").expect("compile app.pc");
        let errs: Vec<&Value> = compiled["diagnostics"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|d| d["severity"] == "error")
            .collect();
        assert!(errs.is_empty(), "app.pc compile errors (w={max_workers}): {errs:?}\n{app_pc}");
        let mounted = compiled["mountedArtifacts"]
            .as_object()
            .expect("mountedArtifacts map");
        for expected_target in ["custom/lottie", "custom/liquid-glass", "custom/marker"] {
            assert!(
                mounted.values().any(|v| v["targetId"] == expected_target),
                "mountedArtifacts must include `{expected_target}`: {mounted:?}"
            );
        }

        // Verify ZERO overlapping frames in app.pc (even though both slices requested [40, 40, ...])!
        let doc = paperclip::parse_document(&app_pc, "app.pc").expect("parse app.pc");
        let frames: Vec<[f64; 4]> = doc
            .components
            .iter()
            .filter_map(|c| {
                let ann = c.doc.as_ref()?.annotation("frame")?;
                let get = |k: &str, d: f64| {
                    ann.args
                        .iter()
                        .find(|a| a.name.as_deref() == Some(k))
                        .and_then(|a| a.value.as_f64())
                        .unwrap_or(d)
                };
                Some([
                    get("x", 0.0),
                    get("y", 0.0),
                    get("width", 400.0),
                    get("height", 300.0),
                ])
            })
            .collect();
        assert_eq!(frames.len(), 2);
        let overlaps = frames[0][0] < frames[1][0] + frames[1][2]
            && frames[0][0] + frames[0][2] > frames[1][0]
            && frames[0][1] < frames[1][1] + frames[1][3]
            && frames[0][1] + frames[0][3] > frames[1][1];
        assert!(!overlaps, "Parent frames must NOT overlap: {frames:?}");
    }
}

#[tokio::test]
async fn kitchen_sink_02_cross_platform_swiftui_compose_gpu_skin_and_ferro_synth() {
    // 1. iOS SwiftUI wave -> compiles to REAL Swift 6!
    {
        let arch = concat!(
            r##"{"kind":"tokens","summary":"iOS Optics","themeTokens":{"bg":"#0f1115","accent":"#38bdf8"}}"##,
            "\n",
            r#"{"kind":"slice","name":"ExposureCard","role":"Camera card","frame":[40,40,393,220],"brief":"ISO and shutter card"}"#,
            "\n",
            r#"{"kind":"slice","name":"LensStrip","role":"Lens selector","frame":[40,40,393,120],"brief":"Focal length strip"}"#,
            "\n"
        );
        let mut replies = BTreeMap::new();
        replies.insert(
            "ExposureCard".into(),
            Ok(r#"<div class="flex flex-col gap-3 p-5 rounded-2xl bg-[#0f1115] text-white"><h2 class="text-lg font-semibold">ISO 400</h2><p class="text-sm">1/250s · f/2.0</p></div>"#.into()),
        );
        replies.insert(
            "LensStrip".into(),
            Ok(r#"<div class="flex items-center gap-3 p-4 rounded-xl bg-[#0f1115] text-white"><button class="px-4 py-3 rounded-lg bg-[#38bdf8]">28mm</button><button class="px-4 py-3 rounded-lg">50mm</button></div>"#.into()),
        );
        let designer = Arc::new(KitchenSinkDesigner::new(arch, replies, BTreeMap::new()));
        let store = SessionStore::new(designer, AutoVisionProvider::from_env(), false);
        let (sid, _, _) = store
            .open_session(OpenSessionInput {
                title: Some("iOS Shotgun".into()),
                engine: Some("html".into()),
                ..OpenSessionInput::default()
            })
            .unwrap();
        let out = store
            .run_shotgun(
                &sid,
                ShotgunRequest {
                    prompt: "Build iOS camera controls".into(),
                    target: Some("swiftui".into()),
                    file: Some("ios.pc".into()),
                    ..ShotgunRequest::default()
                },
            )
            .await
            .expect("swiftui shotgun");
        assert_eq!(out.committed_components.len(), 2);
        let compiled = store.compile_pc_engine(&sid, "ios.pc").expect("compile swiftui");
        assert_eq!(compiled["targetId"], "swiftui");
        let swift_code = compiled["payload"]["swift"].as_str().unwrap_or("");
        assert!(
            swift_code.contains("struct ExposureCard") && swift_code.contains("struct LensStrip"),
            "Real Swift 6 code must emit both SwiftUI views: {swift_code}"
        );
    }

    // 2. Android Jetpack Compose wave -> compiles to REAL Kotlin Compose!
    {
        let arch = concat!(
            r##"{"kind":"tokens","summary":"Android Material","themeTokens":{"surface":"#fef7ff","primary":"#6750a4"}}"##,
            "\n",
            r#"{"kind":"slice","name":"PlaybackSheet","role":"Player sheet","frame":[40,40,390,240],"brief":"Audio playback card"}"#,
            "\n",
            r#"{"kind":"slice","name":"QueueTile","role":"Queue row","frame":[40,40,390,110],"brief":"Up next row"}"#,
            "\n"
        );
        let mut replies = BTreeMap::new();
        replies.insert(
            "PlaybackSheet".into(),
            Ok(r#"<div class="flex flex-col gap-3 p-5 rounded-2xl bg-[#fef7ff]"><h2 class="text-lg font-semibold">Now Playing</h2><button class="px-5 py-3 rounded-full bg-[#6750a4] text-white">Pause</button></div>"#.into()),
        );
        replies.insert(
            "QueueTile".into(),
            Ok(r#"<div class="flex items-center justify-between p-4 rounded-xl bg-[#fef7ff]"><span>Track 02</span><span>3:42</span></div>"#.into()),
        );
        let designer = Arc::new(KitchenSinkDesigner::new(arch, replies, BTreeMap::new()));
        let store = SessionStore::new(designer, AutoVisionProvider::from_env(), false);
        let (sid, _, _) = store
            .open_session(OpenSessionInput {
                title: Some("Android Shotgun".into()),
                engine: Some("html".into()),
                ..OpenSessionInput::default()
            })
            .unwrap();
        let out = store
            .run_shotgun(
                &sid,
                ShotgunRequest {
                    prompt: "Build Android music player".into(),
                    target: Some("compose".into()),
                    file: Some("android.pc".into()),
                    ..ShotgunRequest::default()
                },
            )
            .await
            .expect("compose shotgun");
        assert_eq!(out.committed_components.len(), 2);
        let compiled = store.compile_pc_engine(&sid, "android.pc").expect("compile compose");
        assert_eq!(compiled["targetId"], "compose");
        let kotlin_code = compiled["payload"]["kotlin"].as_str().unwrap_or("");
        assert!(
            kotlin_code.contains("@Composable") && kotlin_code.contains("fun PlaybackSheet") && kotlin_code.contains("fun QueueTile"),
            "Real Kotlin Jetpack Compose code must emit both composables: {kotlin_code}"
        );
    }

    // 3. Portable GPU Skin (`target dotwork/skin`) native `.pc` wave -> compiles with 0 errors!
    {
        let arch = concat!(
            r#"{"kind":"tokens","summary":"Skin","themeTokens":{}}"#,
            "\n",
            r#"{"kind":"slice","name":"AuroraBackdrop","role":"GPU Skin","frame":[40,40,420,280],"brief":"Aurora shader skin"}"#,
            "\n"
        );
        let mut replies = BTreeMap::new();
        replies.insert(
            "AuroraBackdrop".into(),
            Ok(r#"public component AuroraBackdrop {
  render Skin root(temporal: continuous, mixSpace: oklab) {
    Pass main(kind: wgsl, entry: "aurora.wgsl")
  }
}"#
            .into()),
        );
        let designer = Arc::new(KitchenSinkDesigner::new(arch, replies, BTreeMap::new()));
        let store = SessionStore::new(designer, AutoVisionProvider::from_env(), false);
        let (sid, _, _) = store
            .open_session(OpenSessionInput {
                title: Some("GPU Skin Shotgun".into()),
                engine: Some("html".into()),
                ..OpenSessionInput::default()
            })
            .unwrap();
        let out = store
            .run_shotgun(
                &sid,
                ShotgunRequest {
                    prompt: "Build aurora shader skin".into(),
                    target: Some("dotwork/skin".into()),
                    file: Some("aurora.pc".into()),
                    ..ShotgunRequest::default()
                },
            )
            .await
            .expect("skin shotgun");
        assert_eq!(out.dialect, "pc");
        assert_eq!(out.committed_components, vec!["AuroraBackdrop".to_string()]);
        let compiled = store.compile_pc_engine(&sid, "aurora.pc").expect("compile skin");
        assert_eq!(compiled["targetId"], "dotwork/skin");
        let errs: Vec<&Value> = compiled["diagnostics"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|d| d["severity"] == "error")
            .collect();
        assert!(errs.is_empty(), "aurora.pc compile errors: {errs:?}");
    }

    // 3. Custom Ferro Synth native `.pc` wave -> compiles with custom schema!
    {
        let arch = concat!(
            r#"{"kind":"tokens","summary":"Ferro","themeTokens":{}}"#,
            "\n",
            r#"{"kind":"slice","name":"MercuryStage","role":"Ferro stage","frame":[40,40,420,280],"brief":"Iridescent ferrofluid stage"}"#,
            "\n"
        );
        let mut replies = BTreeMap::new();
        replies.insert(
            "MercuryStage".into(),
            Ok(r#"public component MercuryStage {
  render Surface stage(magnetism: 1.2, iridescence: 1.4, fluidity: 0.9)
}"#
            .into()),
        );
        let designer = Arc::new(KitchenSinkDesigner::new(arch, replies, BTreeMap::new()));
        let store = SessionStore::new(designer, AutoVisionProvider::from_env(), false);
        let (sid, _, _) = store
            .open_session(OpenSessionInput {
                title: Some("Ferro Shotgun".into()),
                engine: Some("html".into()),
                ..OpenSessionInput::default()
            })
            .unwrap();
        store
            .write_engine_file(&sid, "ferro-synth/schema.json", FERRO_SYNTH_SCHEMA)
            .expect("install ferro-synth");
        let out = store
            .run_shotgun(
                &sid,
                ShotgunRequest {
                    prompt: "Build ferrofluid stage".into(),
                    target: Some("custom/ferro-synth".into()),
                    file: Some("ferro.pc".into()),
                    ..ShotgunRequest::default()
                },
            )
            .await
            .expect("ferro shotgun");
        assert_eq!(out.dialect, "pc");
        assert_eq!(out.committed_components, vec!["MercuryStage".to_string()]);
        let compiled = store.compile_pc_engine(&sid, "ferro.pc").expect("compile ferro");
        assert_eq!(compiled["targetId"], "custom/ferro-synth");
        let errs: Vec<&Value> = compiled["diagnostics"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|d| d["severity"] == "error")
            .collect();
        assert!(errs.is_empty(), "ferro.pc compile errors: {errs:?}");
    }
}

#[tokio::test]
async fn kitchen_sink_03_interactive_pipeline_engines_never_hijacked_and_properly_classified() {
    // 1. Brushwork session ("supportsLayerSlicing: true" + "ai_image") MUST route to FullAgent, NOT Shotgun!
    {
        let designer = Arc::new(KitchenSinkDesigner::new(
            "Ready to choose a Brushwork painting style — would you like editorial ink or warm gouache?",
            BTreeMap::new(),
            BTreeMap::new(),
        ));
        let store = SessionStore::new(designer.clone(), AutoVisionProvider::from_env(), false);
        let (sid, _, _) = store
            .open_session(OpenSessionInput {
                title: Some("Brushwork Guard".into()),
                engine: Some("html".into()),
                ..OpenSessionInput::default()
            })
            .unwrap();
        store
            .write_pc_file(
                &sid,
                "story.pc",
                "target dotwork/brushwork\npublic component BookRoot {\n  render Book b(name: \"Story\") {\n    Scene s1(name: \"Opening\")\n  }\n}\n",
                "designer",
            )
            .unwrap();

        let (outcome, _) = store
            .designer_turn_with_options(
                &sid,
                "Build a 3-scene dashboard storybook with multiple panels".into(),
                vec![],
                None,
                None,
                None,
            )
            .await
            .expect("brushwork designer turn");
        assert!(
            !outcome.agent_steps.iter().any(|s| s["action"] == "dotwork_shotgun"),
            "Brushwork interactive-pipeline session must NEVER be hijacked into text-only Shotgun: {outcome:?}"
        );
        assert_eq!(designer.worker_calls.load(Ordering::SeqCst), 0);
    }

    // 2. Custom engine declaring `pipeline.intakeQuestions` (DW Beyond Wave 1 forward-compat!)
    //    is ALSO protected from Shotgun hijacking AND classified as interactive in HTML waves!
    {
        let arch = concat!(
            r#"{"kind":"tokens","summary":"Test","themeTokens":{}}"#,
            "\n",
            r#"{"kind":"slice","name":"AttemptedBrushwork","target":"dotwork/brushwork","file":"bad_bw.pc","role":"Fallback","frame":[40,40,360,220],"brief":"Placeholder card"}"#,
            "\n"
        );
        let mut replies = BTreeMap::new();
        replies.insert(
            "AttemptedBrushwork".into(),
            Ok("<section class=\"p-6 rounded-xl border\"><h3>Artwork Slot</h3></section>".into()),
        );
        let designer = Arc::new(KitchenSinkDesigner::new(arch, replies, BTreeMap::new()));
        let store = SessionStore::new(designer.clone(), AutoVisionProvider::from_env(), false);
        let (sid, _, _) = store
            .open_session(OpenSessionInput {
                title: Some("Intake Guard".into()),
                engine: Some("html".into()),
                ..OpenSessionInput::default()
            })
            .unwrap();
        store
            .write_engine_file(&sid, "scene-3d-intake/schema.json", CUSTOM_3D_INTAKE_SCHEMA)
            .unwrap();
        store
            .write_engine_file(&sid, "lottie/schema.json", LOTTIE_SCHEMA)
            .unwrap();
        store
            .write_pc_file(
                &sid,
                "app.pc",
                "target html\npublic component Root { render div { text \"Hi\" } }\n",
                "designer",
            )
            .unwrap();

        let out = store
            .run_shotgun(
                &sid,
                ShotgunRequest {
                    prompt: "Build a landing page with 3D model and Lottie".into(),
                    ..ShotgunRequest::default()
                },
            )
            .await
            .expect("mixed media wave with interactive engines installed");

        let arch_user = &designer.seen_architect_user.lock()[0];
        assert!(
            arch_user.contains("Installed mixed-media engines:") && arch_user.contains("custom/lottie"),
            "Declarative custom/lottie must be advertised as a direct engine: {arch_user}"
        );
        assert!(
            arch_user.contains("Interactive-pipeline engines")
                && arch_user.contains("dotwork/brushwork")
                && arch_user.contains("custom/scene-3d-intake"),
            "Brushwork + custom intakeQuestions engine must be separated into Interactive-pipeline engines: {arch_user}"
        );
        // Even when the Architect tried to assign `dotwork/brushwork`, Shotgun safely kept it
        // in `app.pc` (`target html`) instead of creating a broken raw brushwork file!
        assert!(
            store.read_pc_file(&sid, "bad_bw.pc").unwrap().is_none(),
            "Shotgun must NOT create raw .pc file for interactive-pipeline target dotwork/brushwork"
        );
        assert_eq!(out.slices[0].target.as_deref(), Some("html"));
        assert_eq!(out.slices[0].file.as_deref(), Some("app.pc"));
    }
}

#[tokio::test]
async fn kitchen_sink_04_child_failure_never_deadlocks_parent_and_cancel_cleans_all_files() {
    // 1. Child slice fails with LLM error -> parent MUST NOT deadlock and MUST still commit!
    {
        let arch = concat!(
            r#"{"kind":"tokens","summary":"Resilience","themeTokens":{}}"#,
            "\n",
            r#"{"kind":"slice","name":"BrokenLottie","target":"custom/lottie","file":"broken_lottie.pc","role":"Broken child","frame":[40,40,240,240],"brief":"Fails"}"#,
            "\n",
            r#"{"kind":"slice","name":"ResilientCard","role":"Parent card","frame":[40,40,400,240],"brief":"Still commits"}"#,
            "\n"
        );
        let mut replies = BTreeMap::new();
        replies.insert("BrokenLottie".into(), Err("simulated upstream 503".into()));
        replies.insert(
            "ResilientCard".into(),
            Ok("<section class=\"p-6 rounded-xl\"><h3>Still Works</h3></section>".into()),
        );
        let designer = Arc::new(KitchenSinkDesigner::new(arch, replies, BTreeMap::new()));
        let store = SessionStore::new(designer, AutoVisionProvider::from_env(), false);
        let (sid, _, _) = store
            .open_session(OpenSessionInput {
                title: Some("Resilience Test".into()),
                engine: Some("html".into()),
                ..OpenSessionInput::default()
            })
            .unwrap();
        store
            .write_engine_file(&sid, "lottie/schema.json", LOTTIE_SCHEMA)
            .unwrap();

        let out = tokio::time::timeout(
            Duration::from_secs(5),
            store.run_shotgun(
                &sid,
                ShotgunRequest {
                    prompt: "Build resilient showcase".into(),
                    ..ShotgunRequest::default()
                },
            ),
        )
        .await
        .expect("Parent must NOT deadlock when child slice fails")
        .expect("run_shotgun finishes cleanly");

        assert_eq!(out.committed_components, vec!["ResilientCard".to_string()]);
        assert!(
            out.slices
                .iter()
                .any(|s| s.name == "BrokenLottie" && s.status == "failed"),
            "BrokenLottie should report failed cleanly: {:?}",
            out.slices
        );
    }

    // 2. Mid-flight cancellation of multi-file wave clears EVERY streaming preview across ALL files!
    {
        let arch = concat!(
            r#"{"kind":"tokens","summary":"Cancel","themeTokens":{}}"#,
            "\n",
            r#"{"kind":"slice","name":"SlowLottie","target":"custom/lottie","file":"slow_lottie.pc","role":"Slow child","frame":[40,40,240,240],"brief":"Slow"}"#,
            "\n",
            r#"{"kind":"slice","name":"SlowCard","role":"Slow card","frame":[40,40,400,240],"brief":"Slow card"}"#,
            "\n"
        );
        let mut delays = BTreeMap::new();
        delays.insert("SlowLottie".into(), 5_000);
        delays.insert("SlowCard".into(), 5_000);
        let designer = Arc::new(KitchenSinkDesigner::new(arch, BTreeMap::new(), delays));
        let store = SessionStore::new(designer, AutoVisionProvider::from_env(), false);
        let (sid, _, _) = store
            .open_session(OpenSessionInput {
                title: Some("Multi-File Cancel Test".into()),
                engine: Some("html".into()),
                ..OpenSessionInput::default()
            })
            .unwrap();
        store
            .write_engine_file(&sid, "lottie/schema.json", LOTTIE_SCHEMA)
            .unwrap();

        // Cancel after 60ms (after Architect has emitted both slices and ghost artboards are live!)
        let cancelled = tokio::time::timeout(
            Duration::from_millis(60),
            store.run_shotgun(
                &sid,
                ShotgunRequest {
                    prompt: "Build slow multi-file showcase".into(),
                    ..ShotgunRequest::default()
                },
            ),
        )
        .await;
        assert!(cancelled.is_err(), "Expected mid-flight timeout/cancellation");

        // Verify RAII ShotgunStreamCleanupGuard cleared ALL streaming buffers across ALL files!
        let (_rev, snap) = store.snapshot(&sid).expect("session snapshot");
        assert!(
            snap.get("streamingPcBuffers")
                .and_then(Value::as_object)
                .map_or(true, |m| m.is_empty()),
            "Multi-file cancel must leave 0 orphaned streaming buffers: {snap}"
        );
    }
}

/// Opt-in REAL live-LLM smoke test (zero mocks — uses `LlmDesignerProvider::from_env()`, e.g.
/// local `claude` CLI or `GEMINI_API_KEY` / `ANTHROPIC_API_KEY`). Run manually with:
/// `RUSTC_WRAPPER='' cargo test --manifest-path libs/rust/Cargo.toml -p dotwork-server --test shotgun_multimedia_e2e live_llm -- --ignored --nocapture`
#[tokio::test]
#[ignore]
async fn live_llm_mixed_media_shotgun_smoke() {
    let provider = dotwork_server::designer::LlmDesignerProvider::from_env();
    let caps = provider.capabilities();
    assert!(
        caps.ready,
        "live_llm_mixed_media_shotgun_smoke requires claude CLI or GEMINI_API_KEY/ANTHROPIC_API_KEY"
    );
    eprintln!("[live-smoke] provider={} model={} fast={}", caps.provider, caps.model, provider.fast_model());

    let store = SessionStore::new(provider, AutoVisionProvider::from_env(), false);
    let (sid, _, _) = store
        .open_session(OpenSessionInput {
            title: Some("Live LLM Mixed-Media Shotgun".into()),
            engine: Some("html".into()),
            ..OpenSessionInput::default()
        })
        .expect("open session");

    store
        .write_engine_file(&sid, "lottie/schema.json", LOTTIE_SCHEMA)
        .expect("install lottie");
    store
        .write_engine_file(&sid, "liquid-glass/schema.json", LIQUID_GLASS_SCHEMA)
        .expect("install liquid-glass");
    store
        .write_engine_file(&sid, "marker/schema.json", MARKER_SCHEMA)
        .expect("install marker");
    store
        .write_pc_file(
            &sid,
            "tokens.pc",
            "target any\n\npublic token surface = #faf7f2\npublic token ink = #171412\npublic token accent = #d94e2a\n",
            "designer",
        )
        .expect("seed tokens");
    store
        .write_pc_file(&sid, "app.pc", "target html\n\nimport \"./tokens.pc\" as t\n", "designer")
        .expect("seed app.pc");

    let out = store
        .run_shotgun(
            &sid,
            ShotgunRequest {
                prompt: "Build a 2-card launch showcase: include a custom/lottie rocket animation component (`HeroLottie` in `hero_lottie.pc`) mounted inside a `HeroCard`, plus a compact `PricingCard`.".into(),
                max_workers: Some(4),
                ..ShotgunRequest::default()
            },
        )
        .await
        .expect("live run_shotgun");

    eprintln!(
        "[live-smoke] elapsed={}ms plan={}ms fanout={}ms pipelined={} committed={:?}",
        out.elapsed_ms, out.plan_ms, out.fanout_ms, out.pipelined, out.committed_components
    );
    for sl in &out.slices {
        eprintln!("[live-smoke] slice={sl:?}");
    }
    assert!(
        !out.committed_components.is_empty(),
        "Live LLM must commit components: {:?}",
        out.slices
    );

    let app_pc = store.read_pc_file(&sid, "app.pc").unwrap().unwrap_or_default();
    eprintln!("[live-smoke] --- app.pc ---\n{app_pc}");
    let compiled = store.compile_pc_engine(&sid, "app.pc").expect("compile app.pc");
    let errs: Vec<&Value> = compiled["diagnostics"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|d| d["severity"] == "error")
        .collect();
    let mounted = compiled["mountedArtifacts"]
        .as_object()
        .cloned()
        .unwrap_or_default();
    eprintln!(
        "[live-smoke] compile_errors={:?} mounted_targets={:?}",
        errs,
        mounted.iter().map(|(k, v)| (k, &v["targetId"])).collect::<Vec<_>>()
    );
    assert!(errs.is_empty(), "Live LLM app.pc must compile with 0 errors: {errs:?}\n{app_pc}");
    assert!(
        mounted.values().any(|v| v["targetId"] == "custom/lottie"),
        "Live LLM app.pc must mount real custom/lottie child artifact: {mounted:?}\n{app_pc}"
    );
}
