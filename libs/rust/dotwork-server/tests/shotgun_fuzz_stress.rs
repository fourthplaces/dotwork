//! Adversarial Chaos & Property Fuzz Suite for Universal Mixed-Media Shotgun.
//!
//! Deliberately throws worst-case concurrency, out-of-order Architect streams, duplicate shared
//! child mounts, live human co-edits, child failures, 1-shot syntax repairs, and malformed
//! partial HTML/PC streams at a REAL `SessionStore` with deterministic seeds so every edge case
//! is reproducible and mathematically hardened.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

use dotwork_paperclip::slice::{
    compile_ui_slice, compile_ui_slice_streaming, UiSliceSource, UiSliceSpec,
};
use dotwork_server::designer::{
    DesignerCapabilities, DesignerFuture, DesignerProvider, DesignerTurnInput, DesignerTurnOutput,
    TokenDeltaCallback, VisionImageInput, VisionTextFuture,
};
use dotwork_server::{
    Actor, AutoVisionProvider, ConflictPolicy, OpenSessionInput, ParticipantKind, SessionStore,
    ShotgunRequest, StateOp,
};
use paperclip::{Expr, MutationOp};
use parking_lot::Mutex;
use serde_json::Value;

const LOTTIE_SCHEMA: &str =
    include_str!("../../../../examples/paperclip/engines/lottie/schema.json");
const LIQUID_GLASS_SCHEMA: &str =
    include_str!("../../../../examples/paperclip/engines/liquid-glass/schema.json");
const MARKER_SCHEMA: &str = include_str!("../../../../engines/marker/schema.json");

struct SplitMix64(u64);
impl SplitMix64 {
    fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e3779b97f4a7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
        z ^ (z >> 31)
    }
    fn range(&mut self, lo: u64, hi: u64) -> u64 {
        lo + (self.next_u64() % (hi - lo + 1))
    }
    fn chance(&mut self, pct: u64) -> bool {
        (self.next_u64() % 100) < pct
    }
}

#[derive(Clone)]
struct ScriptedWorkerSpec {
    first_reply: Result<String, String>,
    repair_reply: Option<String>,
    delay_ms: u64,
}

struct ChaosDesigner {
    architect_lines: Vec<(String, u64)>,
    workers: Arc<Mutex<BTreeMap<String, ScriptedWorkerSpec>>>,
    seen_counts: Arc<Mutex<BTreeMap<String, usize>>>,
    total_worker_calls: Arc<AtomicUsize>,
}

impl ChaosDesigner {
    fn new(
        architect_lines: Vec<(String, u64)>,
        workers: BTreeMap<String, ScriptedWorkerSpec>,
    ) -> Self {
        Self {
            architect_lines,
            workers: Arc::new(Mutex::new(workers)),
            seen_counts: Arc::new(Mutex::new(BTreeMap::new())),
            total_worker_calls: Arc::new(AtomicUsize::new(0)),
        }
    }
}

impl DesignerProvider for ChaosDesigner {
    fn capabilities(&self) -> DesignerCapabilities {
        DesignerCapabilities {
            ready: true,
            provider: "chaos-mock".into(),
            model: "gemini-2.5-pro-chaos".into(),
            has_gemini: true,
            has_anthropic: false,
            ..Default::default()
        }
    }

    fn fast_model(&self) -> String {
        "gemini-2.5-flash-lite-chaos".into()
    }

    fn turn<'a>(&'a self, _input: &'a DesignerTurnInput) -> DesignerFuture<'a> {
        Box::pin(async {
            Ok(DesignerTurnOutput {
                provider: "chaos-mock".into(),
                model: "chaos-mock".into(),
                reply: "ok".into(),
                patch: Default::default(),
            })
        })
    }

    fn vision_text_stream<'a>(
        &'a self,
        _system: &'a str,
        _user: &'a str,
        _images: &'a [VisionImageInput],
        on_delta: TokenDeltaCallback,
    ) -> VisionTextFuture<'a> {
        let lines = self.architect_lines.clone();
        Box::pin(async move {
            let mut full = String::new();
            for (line, delay) in lines {
                if delay > 0 {
                    tokio::time::sleep(Duration::from_millis(delay)).await;
                }
                on_delta(&line);
                on_delta("\n");
                full.push_str(&line);
                full.push('\n');
            }
            Ok(full)
        })
    }

    fn fast_text_stream<'a>(
        &'a self,
        _system: &'a str,
        user: &'a str,
        on_delta: TokenDeltaCallback,
    ) -> VisionTextFuture<'a> {
        self.total_worker_calls.fetch_add(1, Ordering::SeqCst);
        let comp_name = user.split('`').nth(1).unwrap_or("Unknown").to_string();
        let attempt = {
            let mut counts = self.seen_counts.lock();
            let c = counts.entry(comp_name.clone()).or_insert(0);
            *c += 1;
            *c
        };
        let spec = self.workers.lock().get(&comp_name).cloned();
        Box::pin(async move {
            let Some(spec) = spec else {
                return Ok(format!("<section class=\"p-4\"><h3>{comp_name}</h3></section>"));
            };
            if spec.delay_ms > 0 {
                tokio::time::sleep(Duration::from_millis(spec.delay_ms)).await;
            }
            let res = if attempt > 1 {
                if let Some(rep) = spec.repair_reply {
                    Ok(rep)
                } else {
                    spec.first_reply
                }
            } else {
                spec.first_reply
            };
            match res {
                Ok(text) => {
                    for chunk in text.as_bytes().chunks(32) {
                        on_delta(&String::from_utf8_lossy(chunk));
                    }
                    Ok(text)
                }
                Err(err) => Err(err),
            }
        })
    }
}

fn setup_session(designer: Arc<ChaosDesigner>, title: &str) -> (Arc<SessionStore>, String) {
    let store = SessionStore::new(designer, AutoVisionProvider::from_env(), false);
    let (sid, _, _) = store
        .open_session(OpenSessionInput {
            title: Some(title.into()),
            engine: Some("html".into()),
            ..OpenSessionInput::default()
        })
        .expect("open session");
    store
        .write_engine_file(&sid, "lottie/schema.json", LOTTIE_SCHEMA)
        .unwrap();
    store
        .write_engine_file(&sid, "liquid-glass/schema.json", LIQUID_GLASS_SCHEMA)
        .unwrap();
    store
        .write_engine_file(&sid, "marker/schema.json", MARKER_SCHEMA)
        .unwrap();
    store
        .write_pc_file(
            &sid,
            "tokens.pc",
            "target any\n\npublic token surface = #faf7f2\npublic token ink = #171412\n",
            "designer",
        )
        .unwrap();
    store
        .write_pc_file(
            &sid,
            "app.pc",
            r#"target html

import "./tokens.pc" as t

/** @frame(x: 40, y: 40, width: 320, height: 180) */
public component ExistingHero {
  render section heroRoot {
    style {
      padding: 16px
      background: var(t.surface)
    }
    h1 title {
      text "Existing"
    }
  }
}
"#,
            "designer",
        )
        .unwrap();
    (store, sid)
}

#[tokio::test]
async fn regression_three_parents_mounting_same_child_concurrently_all_commit_with_single_import() {
    let arch_lines = vec![
        (r#"{"kind":"tokens","summary":"Shared mount","themeTokens":{}}"#.into(), 0),
        (r#"{"kind":"slice","name":"SharedOrb","target":"custom/lottie","file":"shared_orb.pc","role":"Shared Lottie","frame":[40,40,200,200],"brief":"Orb"}"#.into(), 2),
        (r#"{"kind":"slice","name":"CardAlpha","role":"Card A","frame":[40,40,360,240],"brief":"Mounts SharedOrb"}"#.into(), 2),
        (r#"{"kind":"slice","name":"CardBeta","role":"Card B","frame":[40,40,360,240],"brief":"Mounts SharedOrb"}"#.into(), 2),
        (r#"{"kind":"slice","name":"CardGamma","role":"Card C","frame":[40,40,360,240],"brief":"Mounts SharedOrb"}"#.into(), 2),
    ];
    let mut workers = BTreeMap::new();
    workers.insert(
        "SharedOrb".into(),
        ScriptedWorkerSpec {
            first_reply: Ok("public component SharedOrb {\n  render Lottie stage(src: \"pulse-orb\", playing: true)\n}".into()),
            repair_reply: None,
            delay_ms: 25,
        },
    );
    for card in ["CardAlpha", "CardBeta", "CardGamma"] {
        workers.insert(
            card.into(),
            ScriptedWorkerSpec {
                first_reply: Ok(format!(
                    "<section class=\"p-6 rounded-xl\"><SharedOrb class=\"w-24 h-24\" /><h3>{card}</h3></section>"
                )),
                repair_reply: None,
                delay_ms: 5,
            },
        );
    }

    let designer = Arc::new(ChaosDesigner::new(arch_lines, workers));
    let (store, sid) = setup_session(designer, "Shared Mount Concurrency");

    let out = tokio::time::timeout(
        Duration::from_secs(5),
        store.run_shotgun(
            &sid,
            ShotgunRequest {
                prompt: "Build 3 cards sharing SharedOrb".into(),
                max_workers: Some(4),
                ..ShotgunRequest::default()
            },
        ),
    )
    .await
    .expect("must not deadlock")
    .expect("run_shotgun");

    assert_eq!(
        out.committed_components.len(),
        4,
        "ALL 3 parent cards mounting the SAME child MUST commit (zero duplicate EnsureImport conflict!): {:?}",
        out.slices
    );
    let app_pc = store.read_pc_file(&sid, "app.pc").unwrap().unwrap();
    assert_eq!(
        app_pc.matches("./shared_orb.pc").count(),
        1,
        "import ./shared_orb.pc must appear exactly ONCE in app.pc:\n{app_pc}"
    );
    let compiled = store.compile_pc_engine(&sid, "app.pc").expect("compile");
    let errs: Vec<&Value> = compiled["diagnostics"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|d| d["severity"] == "error")
        .collect();
    assert!(errs.is_empty(), "compile errors: {errs:?}\n{app_pc}");
}

#[tokio::test]
async fn regression_out_of_order_architect_emits_parent_before_child_and_still_mounts_cleanly() {
    // Parent `EarlyHero` is emitted on line 2 (`t=2ms`) and finishes streaming at `t=5ms` —
    // BEFORE Architect even emits child `LateLottie` on line 3 (`t=40ms`)!
    let arch_lines = vec![
        (r#"{"kind":"tokens","summary":"Out-of-order","themeTokens":{}}"#.into(), 0),
        (r#"{"kind":"slice","name":"EarlyHero","role":"Hero","frame":[40,40,420,280],"brief":"Mounts LateLottie"}"#.into(), 2),
        (r#"{"kind":"slice","name":"LateLottie","target":"custom/lottie","file":"late_lottie.pc","role":"Lottie","frame":[40,40,220,220],"brief":"Rocket"}"#.into(), 40),
    ];
    let mut workers = BTreeMap::new();
    workers.insert(
        "EarlyHero".into(),
        ScriptedWorkerSpec {
            first_reply: Ok("<section class=\"p-6\"><LateLottie class=\"w-40 h-40 rounded-xl\" /><h2>Early Hero</h2></section>".into()),
            repair_reply: None,
            delay_ms: 3,
        },
    );
    workers.insert(
        "LateLottie".into(),
        ScriptedWorkerSpec {
            first_reply: Ok("public component LateLottie {\n  render Lottie stage(src: \"rocket-launch\", playing: true)\n}".into()),
            repair_reply: None,
            delay_ms: 15,
        },
    );

    let designer = Arc::new(ChaosDesigner::new(arch_lines, workers));
    let (store, sid) = setup_session(designer, "Out-of-Order Mount");

    let out = tokio::time::timeout(
        Duration::from_secs(5),
        store.run_shotgun(
            &sid,
            ShotgunRequest {
                prompt: "Build out-of-order hero + lottie".into(),
                max_workers: Some(4),
                ..ShotgunRequest::default()
            },
        ),
    )
    .await
    .expect("must not deadlock")
    .expect("run_shotgun");

    assert_eq!(out.committed_components.len(), 2, "{:?}", out.slices);
    let app_pc = store.read_pc_file(&sid, "app.pc").unwrap().unwrap();
    assert!(
        app_pc.contains("./late_lottie.pc") && app_pc.contains("160px"),
        "Out-of-order parent must wait for Architect + LateLottie, auto-import, and preserve w-40 (160px):\n{app_pc}"
    );
    let compiled = store.compile_pc_engine(&sid, "app.pc").expect("compile");
    let errs: Vec<&Value> = compiled["diagnostics"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|d| d["severity"] == "error")
        .collect();
    assert!(errs.is_empty(), "compile errors: {errs:?}\n{app_pc}");
    let mounted = compiled["mountedArtifacts"].as_object().unwrap();
    assert!(
        mounted.values().any(|v| v["targetId"] == "custom/lottie"),
        "LateLottie must be mounted in app.pc: {mounted:?}"
    );
}

#[tokio::test]
async fn fuzz_03_forty_randomized_mixed_media_concurrency_waves_with_live_human_coedits() {
    let mut rng = SplitMix64(0xD07_C4A0_5040);

    for wave in 0..40 {
        let max_workers = [1usize, 2, 4, 8][(rng.next_u64() as usize) % 4];
        let reverse_order = rng.chance(40); // 40% out-of-order parent-before-child!
        let fail_child = rng.chance(20); // 20% child LLM failure!
        let syntax_slip_child = !fail_child && rng.chance(25); // 25% 1-shot self-repair!
        let num_parents = rng.range(2, 4) as usize;
        let child_engine_idx = rng.range(0, 2);
        let (child_target, child_file, child_name, valid_child_pc) = match child_engine_idx {
            0 => (
                "custom/lottie",
                "wave_lottie.pc",
                "WaveLottie",
                "public component WaveLottie {\n  render Lottie stage(src: \"pulse-orb\", playing: true)\n}",
            ),
            1 => (
                "custom/liquid-glass",
                "wave_glass.pc",
                "WaveGlass",
                "public component WaveGlass {\n  render Surface orb(viscosity: 0.4, refraction: 0.6)\n}",
            ),
            _ => (
                "custom/marker",
                "wave_marker.pc",
                "WaveMarker",
                "public component WaveMarker {\n  render Stage root(animate: true) {\n    Mark m(text: \"Note\", variant: \"underline\")\n  }\n}",
            ),
        };

        let child_line = format!(
            r#"{{"kind":"slice","name":"{child_name}","target":"{child_target}","file":"{child_file}","role":"FX","frame":[40,40,220,220],"brief":"FX"}}"#
        );
        let mut parent_lines = Vec::new();
        let mut workers = BTreeMap::new();
        workers.insert(
            child_name.to_string(),
            ScriptedWorkerSpec {
                first_reply: if fail_child {
                    Err("chaos 503".into())
                } else if syntax_slip_child {
                    Ok("public component Broken { render {{{".into())
                } else {
                    Ok(valid_child_pc.to_string())
                },
                repair_reply: if syntax_slip_child {
                    Some(valid_child_pc.to_string())
                } else {
                    None
                },
                delay_ms: rng.range(0, 25),
            },
        );

        for p in 0..num_parents {
            let pname = format!("ParentCard{p}");
            let px = rng.range(0, 200);
            let py = rng.range(0, 200);
            parent_lines.push((
                format!(
                    r#"{{"kind":"slice","name":"{pname}","role":"Card","frame":[{px},{py},360,220],"brief":"Card {p}"}}"#
                ),
                rng.range(0, 8),
            ));
            let mount_snippet = if !fail_child {
                format!("<{child_name} class=\"w-32 h-32 rounded-xl\" />")
            } else {
                String::new()
            };
            workers.insert(
                pname.clone(),
                ScriptedWorkerSpec {
                    first_reply: Ok(format!(
                        "<section class=\"flex flex-col gap-3 p-5 rounded-xl\">{mount_snippet}<h3>{pname}</h3></section>"
                    )),
                    repair_reply: None,
                    delay_ms: rng.range(0, 25),
                },
            );
        }

        let mut arch_lines = vec![(
            r#"{"kind":"tokens","summary":"Chaos wave","themeTokens":{}}"#.to_string(),
            0,
        )];
        if reverse_order {
            arch_lines.extend(parent_lines);
            arch_lines.push((child_line, rng.range(5, 25)));
        } else {
            arch_lines.push((child_line, rng.range(0, 8)));
            arch_lines.extend(parent_lines);
        }

        let designer = Arc::new(ChaosDesigner::new(arch_lines, workers));
        let (store, sid) = setup_session(designer, &format!("Chaos Wave {wave}"));

        // Fire a concurrent human Designer style edit on `ExistingHero` MID-WAVE!
        let human_store = store.clone();
        let human_sid = sid.clone();
        let human_delay = rng.range(2, 20);
        let human_task = tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(human_delay)).await;
            let _ = human_store.reconcile_batch(
                &human_sid,
                Actor::new("human:craig", ParticipantKind::Human, "Craig"),
                "Human style tweak",
                None,
                vec![StateOp::Pc {
                    path: "app.pc".into(),
                    op: MutationOp::SetElementStyleDecl {
                        element_id: "heroRoot".into(),
                        variant_combo: vec![],
                        property: "padding".into(),
                        value: Expr::Measurement {
                            value: 32.0,
                            unit: "px".into(),
                        },
                    },
                }],
                ConflictPolicy::LastWriteWins,
            );
        });

        let out = tokio::time::timeout(
            Duration::from_secs(5),
            store.run_shotgun(
                &sid,
                ShotgunRequest {
                    prompt: format!("Chaos wave {wave}"),
                    max_workers: Some(max_workers),
                    ..ShotgunRequest::default()
                },
            ),
        )
        .await
        .unwrap_or_else(|_| {
            panic!("Wave {wave} DEADLOCKED (w={max_workers}, rev={reverse_order}, fail={fail_child})")
        })
        .expect("run_shotgun");
        human_task.await.unwrap();

        // Invariant 1: Every healthy parent committed!
        for p in 0..num_parents {
            let pname = format!("ParentCard{p}");
            assert!(
                out.committed_components.contains(&pname),
                "Wave {wave} (w={max_workers}, rev={reverse_order}, fail={fail_child}) dropped healthy parent `{pname}`: {:?}",
                out.slices
            );
        }
        // Invariant 2: Live human designer edit (`padding: 32px`) SURVIVED untouched!
        let app_pc = store.read_pc_file(&sid, "app.pc").unwrap().unwrap();
        assert!(
            app_pc.contains("padding: 32px"),
            "Wave {wave} clobbered concurrent human Designer edit on ExistingHero!\n{app_pc}"
        );
        // Invariant 3: ZERO overlapping artboards in `app.pc`!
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
        for i in 0..frames.len() {
            for j in (i + 1)..frames.len() {
                let a = frames[i];
                let b = frames[j];
                let overlaps = a[0] < b[0] + b[2]
                    && a[0] + a[2] > b[0]
                    && a[1] < b[1] + b[3]
                    && a[1] + a[3] > b[1];
                assert!(!overlaps, "Wave {wave} overlapping frames {a:?} vs {b:?}");
            }
        }
        // Invariant 4: Clean compile + mounted artifact when child succeeded!
        if !fail_child {
            let compiled = store.compile_pc_engine(&sid, "app.pc").expect("compile app.pc");
            let errs: Vec<&Value> = compiled["diagnostics"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|d| d["severity"] == "error")
                .collect();
            assert!(
                errs.is_empty(),
                "Wave {wave} (w={max_workers}, rev={reverse_order}) compile errors: {errs:?}\n{app_pc}"
            );
            let mounted = compiled["mountedArtifacts"].as_object().unwrap();
            assert!(
                mounted.values().any(|v| v["targetId"] == child_target),
                "Wave {wave} missing mounted {child_target}: {mounted:?}"
            );
        }
        // Invariant 5: Zero orphaned streaming preview buffers!
        let (_rev, snap) = store.snapshot(&sid).unwrap();
        assert!(
            snap.get("streamingPcBuffers")
                .and_then(Value::as_object)
                .map_or(true, |m| m.is_empty()),
            "Wave {wave} leaked streaming buffers!"
        );
    }
}

#[test]
fn fuzz_04_compile_ui_slice_and_streaming_300_malformed_prefixes_never_panic() {
    let mut workspace = BTreeMap::new();
    workspace.insert("tokens.pc".into(), "target any\npublic token bg = #faf7f2\n".into());
    workspace.insert(
        "orb.pc".into(),
        "target custom/lottie\npublic component HeroOrb {\n  render Lottie s(src: \"pulse-orb\")\n}\n".into(),
    );

    let corpus = [
        "<section class=\"p-6 flex gap-4\"><HeroOrb class=\"w-48 h-48 rounded-2xl\" style=\"opacity: 0.9; --bad: 1\" /><h2 class=\"text-xl\">Hi 🚀</h2></section>",
        "<div class=\"grid grid-cols-3\"><HeroOrb class=\"w-[137px] h-[91px]\" /><button onclick=\"alert(1)\">Click</button></div>",
        "```pc\npublic component RawPc {\n  render div root {\n    style { padding: 12px }\n    text \"Hello\"\n  }\n}\n```",
        "<section><div class=\"bg-[#123456]\"><HeroOrb",
        "<<<<>>>>\"\"''{{{{}}}}",
        "public component Broken { render Lottie stage(src=",
    ];

    let mut checked = 0usize;
    for sample in corpus {
        let chars: Vec<char> = sample.chars().collect();
        let step = (chars.len() / 50).max(1);
        let mut idx = 1;
        while idx <= chars.len() {
            let prefix: String = chars[..idx].iter().collect();
            for dialect in [
                UiSliceSource::Html(prefix.clone()),
                UiSliceSource::Pc(prefix.clone()),
            ] {
                let spec = UiSliceSpec {
                    name: "FuzzCard".into(),
                    target: "html".into(),
                    source: dialect,
                    frame: Some([40.0, 40.0, 320.0, 200.0]),
                    implements: None,
                    props: BTreeMap::new(),
                    variants: BTreeMap::new(),
                    imports: Vec::new(),
                };
                // Must NEVER panic on any prefix!
                let _ = compile_ui_slice_streaming(&spec, Some("tokens.pc"), "app.pc", &workspace);
                let _ = compile_ui_slice(&spec, Some("tokens.pc"), "app.pc", &workspace);
                checked += 1;
            }
            idx += step;
        }
    }
    assert!(checked >= 300, "Expected >=300 malformed/partial fuzz checks, ran {checked}");
}
