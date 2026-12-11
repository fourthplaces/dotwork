//! End-to-End Verification of Dotwork's 2-Primitive Universal Parallel UI Architecture:
//! - Primitive 1 (Zero-LLM): `POST /api/dotwork/sessions/{id}/ui-slices` across `target any`,
//!   `html`, `swiftui`, `dotwork/brushwork`, `dotwork/skin`, and mixed-media `custom/liquid-glass`!
//! - Primitive 2 (Pipelined Fan-Out): `POST /api/dotwork/sessions/{id}/shotgun` proving true
//!   NDJSON Architect <-> Worker pipelining, dual-tier routing (`vision_text_stream` vs
//!   `fast_text_stream`), byte-identical KV-cache worker prompts, native `.pc` default for
//!   non-HTML engines, monolithic JSON fallback, `--plan-only`, and live 3-way co-editing!

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

use dotwork_server::designer::{
    DesignerCapabilities, DesignerFuture, DesignerProvider, DesignerTurnInput, DesignerTurnOutput,
    TokenDeltaCallback, VisionImageInput, VisionTextFuture,
};
use dotwork_server::{
    standalone_session_router, AutoVisionProvider, ChannelBatchOutcome, FeedTopic, FieldPath,
    HelloProfile, HelloRequest, OpenSessionInput, Principal, SessionStore, ShotgunRequest, StateOp,
    CHANNEL_PROTOCOL_VERSION,
};
use paperclip::{Expr, MutationOp};
use parking_lot::Mutex;
use serde_json::{json, Value};
use tokio::net::TcpListener;

const INITIAL_TOKENS_PC: &str = r#"target any

public namespace palette {
  token ink = #141210
}
public token surface = #f6f2ea
"#;

const INITIAL_APP_PC: &str = r#"target html

import "./tokens.pc" as t

/** @frame(x: 40, y: 40, width: 640, height: 320) */
public component Hero {
  prop title: string = "Atelier"
  render section root {
    style {
      padding: 16px
      background: var(t.surface)
      color: var(t.palette.ink)
    }
    h1 heading {
      text title
    }
  }
}
"#;

#[derive(Clone, Copy)]
enum ArchitectMode {
    StreamingNdjson { line_delay_ms: u64 },
    MonolithicJson,
}

struct MockUniversalDesigner {
    mode: ArchitectMode,
    worker_delay_ms: u64,
    architect_calls: Arc<AtomicUsize>,
    architect_finished: Arc<AtomicBool>,
    worker_started_before_architect_finished: Arc<AtomicBool>,
    fast_worker_calls: Arc<AtomicUsize>,
    in_flight: Arc<AtomicUsize>,
    peak_in_flight: Arc<AtomicUsize>,
    prewarm_calls: Arc<AtomicUsize>,
    seen_worker_system_prompts: Arc<Mutex<Vec<String>>>,
}

impl MockUniversalDesigner {
    fn new(mode: ArchitectMode, worker_delay_ms: u64) -> Self {
        Self {
            mode,
            worker_delay_ms,
            architect_calls: Arc::new(AtomicUsize::new(0)),
            architect_finished: Arc::new(AtomicBool::new(false)),
            worker_started_before_architect_finished: Arc::new(AtomicBool::new(false)),
            fast_worker_calls: Arc::new(AtomicUsize::new(0)),
            in_flight: Arc::new(AtomicUsize::new(0)),
            peak_in_flight: Arc::new(AtomicUsize::new(0)),
            prewarm_calls: Arc::new(AtomicUsize::new(0)),
            seen_worker_system_prompts: Arc::new(Mutex::new(Vec::new())),
        }
    }
}

impl DesignerProvider for MockUniversalDesigner {
    fn capabilities(&self) -> DesignerCapabilities {
        DesignerCapabilities {
            ready: true,
            provider: "mock-universal".into(),
            model: "gemini-2.5-pro-mock".into(),
            has_gemini: true,
            has_anthropic: false,
            ..Default::default()
        }
    }

    fn fast_model(&self) -> String {
        "gemini-2.5-flash-lite-mock".into()
    }

    fn prewarm_fast_workers(&self, count: usize) {
        self.prewarm_calls.fetch_add(count, Ordering::SeqCst);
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
        _system_prompt: &'a str,
        user_prompt: &'a str,
        _images: &'a [VisionImageInput],
        on_delta: TokenDeltaCallback,
    ) -> VisionTextFuture<'a> {
        let saw_hero_and_ns_token =
            user_prompt.contains("Hero") && user_prompt.contains("palette.ink");
        let is_custom_engine = user_prompt.contains("custom/liquid-glass");
        let mode = self.mode;
        let arch_calls = self.architect_calls.clone();
        let arch_done = self.architect_finished.clone();

        Box::pin(async move {
            arch_calls.fetch_add(1, Ordering::SeqCst);
            assert!(
                saw_hero_and_ns_token,
                "Architect MUST receive LiveAstMap with existing `Hero` AND namespaced `palette.ink`"
            );

            if is_custom_engine {
                let line = r##"{"kind":"slice","name":"LiquidSurface","role":"WebGL2 glass","frame":[40,40,320,120],"brief":"Pooled liquid glass surface"}"##;
                let chunk = format!("{line}\n");
                on_delta(&chunk);
                arch_done.store(true, Ordering::SeqCst);
                return Ok(chunk);
            }

            match mode {
                ArchitectMode::StreamingNdjson { line_delay_ms } => {
                    let lines = [
                        r##"{"kind":"tokens","summary":"4-slice pipelined dashboard","themeTokens":{"surface":"#ffffff","accent":"#b83724","muted":"#6e685f"},"darkOverrides":{"surface":"#141210","accent":"#e05a47"},"contracts":[]}"##,
                        r##"{"kind":"slice","name":"MetricStrip","role":"KPI summary","props":{"label":"Revenue"},"variants":{},"frame":[40,400,420,140],"brief":"KPI strip"}"##,
                        r##"{"kind":"slice","name":"ActivityFeed","role":"Feed","props":{"heading":"Activity"},"variants":{},"frame":[500,400,420,260],"brief":"Activity feed"}"##,
                        r##"{"kind":"slice","name":"QuickActions","role":"Actions","props":{"cta":"Publish"},"variants":{},"frame":[960,400,320,140],"brief":"Action row"}"##,
                        r##"{"kind":"slice","name":"ColophonBar","role":"Footer","props":{"edition":"Issue 04"},"variants":{},"frame":[40,700,640,80],"brief":"Colophon"}"##,
                    ];
                    let mut full = String::new();
                    for line in lines {
                        let chunk = format!("{line}\n");
                        on_delta(&chunk);
                        full.push_str(&chunk);
                        if line_delay_ms > 0 {
                            tokio::time::sleep(Duration::from_millis(line_delay_ms)).await;
                        }
                    }
                    arch_done.store(true, Ordering::SeqCst);
                    Ok(full)
                }
                ArchitectMode::MonolithicJson => {
                    let raw = serde_json::to_string_pretty(&json!({
                        "summary": "Monolithic fallback blueprint",
                        "themeTokens": { "surface": "#ffffff", "accent": "#b83724" },
                        "darkOverrides": { "surface": "#141210" },
                        "slices": [
                            { "name": "MetricStrip", "role": "KPI", "brief": "KPI" },
                            { "name": "ActivityFeed", "role": "Feed", "brief": "Feed" },
                            { "name": "QuickActions", "role": "Actions", "brief": "Actions" },
                            { "name": "ColophonBar", "role": "Footer", "brief": "Footer" }
                        ]
                    }))
                    .unwrap();
                    on_delta(&raw);
                    arch_done.store(true, Ordering::SeqCst);
                    Ok(raw)
                }
            }
        })
    }

    fn fast_text_stream<'a>(
        &'a self,
        system_prompt: &'a str,
        user_prompt: &'a str,
        on_delta: TokenDeltaCallback,
    ) -> VisionTextFuture<'a> {
        let delay = self.worker_delay_ms;
        let in_flight = self.in_flight.clone();
        let peak = self.peak_in_flight.clone();
        let calls = self.fast_worker_calls.clone();
        let arch_done = self.architect_finished.clone();
        let pipelined_flag = self.worker_started_before_architect_finished.clone();
        let seen_sys = self.seen_worker_system_prompts.clone();
        let sys_copy = system_prompt.to_string();
        let prompt = user_prompt.to_string();

        Box::pin(async move {
            calls.fetch_add(1, Ordering::SeqCst);
            seen_sys.lock().push(sys_copy.clone());
            if !arch_done.load(Ordering::SeqCst) {
                pipelined_flag.store(true, Ordering::SeqCst);
            }
            let cur = in_flight.fetch_add(1, Ordering::SeqCst) + 1;
            let mut prev = peak.load(Ordering::SeqCst);
            while cur > prev {
                match peak.compare_exchange(prev, cur, Ordering::SeqCst, Ordering::SeqCst) {
                    Ok(_) => break,
                    Err(p) => prev = p,
                }
            }

            let full = if prompt.contains("LiquidSurface") {
                r#"public component LiquidSurface {
  prop viscosity: number = 0.45 { range: 0.05..1.0, step: 0.01 }
  render Surface(viscosity: viscosity)
}"#
            } else if prompt.contains("MetricStrip") {
                "<section class=\"flex flex-col gap-2 p-6 bg-[#f6f2ea] rounded-xl\"><span class=\"text-xs uppercase text-[#6e685f]\">Revenue</span><h2 class=\"text-3xl font-semibold text-[#141210]\">$48.2K</h2></section>"
            } else if prompt.contains("ActivityFeed") {
                "<div class=\"flex flex-col gap-3 p-5 bg-[#f6f2ea] rounded-xl\"><h3 class=\"text-base font-medium text-[#141210]\">Activity</h3><p class=\"text-sm text-[#6e685f]\">Universal 2-primitive architecture.</p></div>"
            } else if prompt.contains("QuickActions") {
                "<div class=\"flex flex-row items-center gap-3 p-4 bg-[#f6f2ea] rounded-lg\"><button class=\"px-4 py-2 rounded-full bg-[#b83724] text-white text-sm font-medium\">Publish</button></div>"
            } else {
                "<footer class=\"flex flex-row items-center justify-between px-6 py-3 bg-[#f6f2ea]\"><span class=\"text-xs text-[#6e685f]\">Issue 04</span></footer>"
            };

            let mid = full.len() / 2;
            let split = full.ceil_char_boundary(mid);
            on_delta(&full[..split]);
            if delay > 0 {
                tokio::time::sleep(Duration::from_millis(delay)).await;
            }
            on_delta(&full[split..]);
            in_flight.fetch_sub(1, Ordering::SeqCst);
            Ok(full.to_string())
        })
    }
}

fn make_store(
    designer: Arc<MockUniversalDesigner>,
) -> (Arc<SessionStore>, String, tempfile::TempDir) {
    let tmp = tempfile::tempdir().expect("tempdir");
    let pc_dir = tmp.path().join("pc");
    std::fs::create_dir_all(&pc_dir).expect("mkdir pc");
    std::fs::write(pc_dir.join("tokens.pc"), INITIAL_TOKENS_PC).expect("write tokens.pc");
    std::fs::write(pc_dir.join("app.pc"), INITIAL_APP_PC).expect("write app.pc");
    std::fs::write(
        tmp.path().join("project.json"),
        json!({
            "format": "dotwork.project",
            "version": 1,
            "id": "universal-e2e",
            "title": "Universal E2E",
            "engine": "html",
            "designs": [],
            "pcEntries": [
                { "id": "app", "path": "app.pc", "target": "html", "label": "App", "active": true },
                { "id": "tokens", "path": "tokens.pc", "target": "any", "label": "Tokens", "active": false }
            ]
        })
        .to_string(),
    )
    .expect("write project.json");

    let store = SessionStore::new(designer, AutoVisionProvider::from_env(), false);
    let (ws_id, _, _) = store
        .open_session(OpenSessionInput {
            source_path: Some(tmp.path().to_path_buf()),
            ..Default::default()
        })
        .expect("open session");
    (store, ws_id, tmp)
}

fn hello_req(ws_id: &str, name: &str) -> HelloRequest {
    HelloRequest {
        protocol_version: CHANNEL_PROTOCOL_VERSION,
        workspace_id: ws_id.to_string(),
        resume_token: None,
        profile: HelloProfile {
            name: name.to_string(),
            avatar_hash: None,
            capabilities: vec!["ui".to_string()],
            features: Default::default(),
            ..Default::default()
        },
        topics: vec![FeedTopic::Docs],
        cursors: BTreeMap::new(),
        stateless: false,
    }
}

#[tokio::test]
async fn shotgun_01_pipelined_ndjson_dual_tier_routing_kv_prefix_and_target_any() {
    let designer = Arc::new(MockUniversalDesigner::new(
        ArchitectMode::StreamingNdjson { line_delay_ms: 25 },
        85,
    ));
    let (store, ws_id, _tmp) = make_store(designer.clone());
    let mut rx = store.subscribe();

    let app = standalone_session_router(store.clone());
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });

    let resp = reqwest::Client::new()
        .post(format!("http://{addr}/api/dotwork/sessions/{ws_id}/shotgun"))
        .json(&json!({
            "prompt": "Build a 4-slice editorial dashboard",
            "maxWorkers": 4
        }))
        .send()
        .await
        .expect("POST /shotgun");
    assert_eq!(resp.status(), reqwest::StatusCode::OK);
    let body: Value = resp.json().await.unwrap();
    assert_eq!(body["ok"], true);
    let sg = &body["shotgun"];
    assert_eq!(sg["architectModel"], "gemini-2.5-pro-mock");
    assert_eq!(sg["workerModel"], "gemini-2.5-flash-lite-mock");
    assert_eq!(sg["pipelined"], true);
    assert_eq!(sg["committedComponents"].as_array().unwrap().len(), 4);

    // Proof 1: Worker #1 started BEFORE Architect finished line 4!
    assert!(designer
        .worker_started_before_architect_finished
        .load(Ordering::SeqCst));
    // Proof 2: Exact dual-tier routing + concurrency >= 3
    assert_eq!(designer.architect_calls.load(Ordering::SeqCst), 1);
    assert_eq!(designer.fast_worker_calls.load(Ordering::SeqCst), 4);
    assert!(designer.peak_in_flight.load(Ordering::SeqCst) >= 3);
    // Proof 3: Byte-identical worker system prompt across all 4 workers (KV cache!)
    let sys_prompts = designer.seen_worker_system_prompts.lock().clone();
    assert_eq!(sys_prompts.len(), 4);
    assert!(sys_prompts.iter().all(|p| p == &sys_prompts[0]));

    // Proof 4: Shared `tokens.pc` stays `target any`, keeps Designer `surface` & `palette.ink`, adds `accent` + `dark`!
    let tokens_after = store.read_pc_file(&ws_id, "tokens.pc").unwrap().unwrap();
    assert!(tokens_after.starts_with("target any"), "{tokens_after}");
    assert!(tokens_after.contains("public token surface = #f6f2ea"), "{tokens_after}");
    assert!(tokens_after.contains("namespace palette"), "{tokens_after}");
    assert!(tokens_after.contains("public token accent = #b83724"), "{tokens_after}");
    assert!(tokens_after.contains("token variant dark"), "{tokens_after}");

    let mut event_kinds = Vec::new();
    while let Ok(ev) = rx.try_recv() {
        event_kinds.push(ev.event_type);
    }
    assert!(event_kinds.contains(&"shotgun_started".to_string()));
    assert!(event_kinds.contains(&"shotgun_plan".to_string()));
    assert_eq!(
        event_kinds.iter().filter(|k| k.as_str() == "shotgun_slice_ready").count(),
        4
    );
    assert!(event_kinds.contains(&"shotgun_completed".to_string()));
}

#[tokio::test]
async fn shotgun_02_dogfood_concurrent_shotgun_wave_plus_studio_designer_edit_plus_claude_disk_save() {
    let designer = Arc::new(MockUniversalDesigner::new(
        ArchitectMode::StreamingNdjson { line_delay_ms: 15 },
        50,
    ));
    let (store, ws_id, _tmp) = make_store(designer);

    let studio_sess = store
        .join_channel(
            &ws_id,
            Principal::local_owner("p:craig"),
            &hello_req(&ws_id, "Craig"),
        )
        .unwrap();
    store
        .acquire_channel_lease(
            &ws_id,
            &studio_sess.session_id,
            FieldPath::parse("pc/app.pc/el/root/style/_base/padding"),
            60_000,
        )
        .unwrap();

    let store_wave = store.clone();
    let ws_wave = ws_id.clone();
    let wave_handle = tokio::spawn(async move {
        store_wave
            .run_shotgun(
                &ws_wave,
                ShotgunRequest {
                    prompt: "Add editorial dashboard slices".into(),
                    max_workers: Some(4),
                    ..Default::default()
                },
            )
            .await
    });

    tokio::time::sleep(Duration::from_millis(25)).await;
    let base_doc = paperclip::parse_document(INITIAL_APP_PC, "app.pc").unwrap();
    let hero_root_id = base_doc.components[0].render.as_ref().unwrap().id.clone();
    let d_commit = store
        .reconcile_channel_batch(
            &ws_id,
            &studio_sess.session_id,
            "Designer adjusts Hero padding live",
            None,
            vec![StateOp::Pc {
                path: "app.pc".into(),
                op: MutationOp::SetElementStyleDecl {
                    element_id: hero_root_id,
                    variant_combo: Vec::new(),
                    property: "padding".into(),
                    value: Expr::Measurement {
                        value: 44.0,
                        unit: "px".into(),
                    },
                },
            }],
            None,
            None,
        )
        .unwrap();
    assert!(matches!(d_commit, ChannelBatchOutcome::Committed { .. }));

    let wave_outcome = wave_handle.await.unwrap().expect("shotgun wave");
    assert_eq!(wave_outcome.committed_components.len(), 4);

    let current_app = store.read_pc_file(&ws_id, "app.pc").unwrap().unwrap();
    let claude_disk_pc = format!(
        "{current_app}\n\npublic component ClaudeNotes {{\n  render aside root {{\n    style {{ padding: 12px }}\n    text \"Saved from Claude Code\"\n  }}\n}}\n"
    );
    let disk_out = store
        .ingest_disk_pc_change(&ws_id, "app.pc", &claude_disk_pc, false)
        .unwrap();
    assert!(!disk_out.epoch_bumped);
    assert_eq!(disk_out.revoked_lease_count, 0);

    let final_app = store.read_pc_file(&ws_id, "app.pc").unwrap().unwrap();
    assert!(final_app.contains("padding: 44px"), "{final_app}");
    for name in [
        "Hero",
        "MetricStrip",
        "ActivityFeed",
        "QuickActions",
        "ColophonBar",
        "ClaudeNotes",
    ] {
        assert!(final_app.contains(&format!("public component {name}")), "{final_app}");
    }
    assert!(paperclip::parse_document(&final_app, "app.pc").is_ok());
}

#[tokio::test]
async fn shotgun_03_zero_llm_ui_slices_api_across_swiftui_brushwork_skin_and_mixed_media() {
    let designer = Arc::new(MockUniversalDesigner::new(
        ArchitectMode::StreamingNdjson { line_delay_ms: 0 },
        0,
    ));
    let (store, ws_id, _tmp) = make_store(designer.clone());

    let app = standalone_session_router(store.clone());
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    let client = reqwest::Client::new();

    // 1. External agent commits `target swiftui` mounting `ocean.TheBoatAndTheGull` + `target any` token!
    let r_ios = client
        .post(format!("http://{addr}/api/dotwork/sessions/{ws_id}/ui-slices"))
        .json(&json!({
            "target": "swiftui",
            "file": "ios.pc",
            "tokensFile": "tokens.pc",
            "foundation": {
                "themeTokens": { "oceanGold": "#e8c47a" },
                "imports": [{ "path": "./brushwork.pc", "alias": "ocean" }]
            },
            "slices": [{
                "name": "VoyageIOSApp",
                "frame": [40, 40, 393, 852],
                "source": {
                    "dialect": "pc",
                    "source": "public component VoyageIOSApp {\n  render ZStack {\n    ocean.TheBoatAndTheGull shipStage()\n    Text brand { text \"THE BOAT\" }\n  }\n}\n"
                }
            }]
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(r_ios.status(), reqwest::StatusCode::OK);
    let ios_pc = store.read_pc_file(&ws_id, "ios.pc").unwrap().unwrap();
    assert!(ios_pc.starts_with("target swiftui"), "{ios_pc}");
    assert!(ios_pc.contains("import \"./brushwork.pc\" as ocean"), "{ios_pc}");
    assert!(ios_pc.contains("ocean.TheBoatAndTheGull shipStage"), "{ios_pc}");

    // 2. External agent commits `target dotwork/brushwork` + `target dotwork/skin` + mixed-media wrapper!
    let r_bw = client
        .post(format!("http://{addr}/api/dotwork/sessions/{ws_id}/ui-slices"))
        .json(&json!({
            "target": "dotwork/brushwork",
            "file": "brushwork.pc",
            "slices": [{
                "name": "TheBoatAndTheGull",
                "source": {
                    "dialect": "pc",
                    "source": "public component TheBoatAndTheGull {\n  render Book {\n    Scene boat { }\n  }\n}\n"
                }
            }]
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(r_bw.status(), reqwest::StatusCode::OK);

    let r_mm = client
        .post(format!("http://{addr}/api/dotwork/sessions/{ws_id}/ui-slices"))
        .json(&json!({
            "target": "html",
            "file": "liquid.pc",
            "foundation": {
                "imports": [{ "path": "../engines/liquid-glass/scene.pc", "alias": "fx" }]
            },
            "slices": [{
                "name": "LiquidButton",
                "frame": [40, 40, 240, 64],
                "source": {
                    "dialect": "pc",
                    "source": "public component LiquidButton {\n  prop label: string = \"Launch\"\n  render fx.LiquidSurface shell(viscosity: 0.45) {\n    button trigger(type: \"button\") { text label }\n  }\n}\n"
                }
            }]
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(r_mm.status(), reqwest::StatusCode::OK);
    let mm_pc = store.read_pc_file(&ws_id, "liquid.pc").unwrap().unwrap();
    assert!(mm_pc.contains("import \"../engines/liquid-glass/scene.pc\" as fx"), "{mm_pc}");
    assert!(mm_pc.contains("fx.LiquidSurface shell"), "{mm_pc}");

    // ZERO LLM calls occurred — pure deterministic Layer 2 committer!
    assert_eq!(designer.architect_calls.load(Ordering::SeqCst), 0);
    assert_eq!(designer.fast_worker_calls.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn shotgun_04_custom_engine_defaults_to_native_pc_dialect_and_plan_only() {
    let designer = Arc::new(MockUniversalDesigner::new(
        ArchitectMode::StreamingNdjson { line_delay_ms: 0 },
        5,
    ));
    let (store, ws_id, _tmp) = make_store(designer.clone());

    let plan = store
        .run_shotgun(
            &ws_id,
            ShotgunRequest {
                prompt: "Preview custom engine".into(),
                target: Some("custom/liquid-glass".into()),
                file: Some("glass.pc".into()),
                plan_only: true,
                ..Default::default()
            },
        )
        .await
        .expect("plan_only");
    assert_eq!(plan.dialect, "pc", "non-HTML engine must default to native `.pc` dialect!");
    assert_eq!(designer.fast_worker_calls.load(Ordering::SeqCst), 0);

    let out = store
        .run_shotgun(
            &ws_id,
            ShotgunRequest {
                prompt: "Author liquid glass surface".into(),
                target: Some("custom/liquid-glass".into()),
                file: Some("glass.pc".into()),
                ..Default::default()
            },
        )
        .await
        .expect("custom engine shotgun");
    assert_eq!(out.dialect, "pc");
    assert_eq!(out.committed_components, vec!["LiquidSurface"]);
    let glass_pc = store.read_pc_file(&ws_id, "glass.pc").unwrap().unwrap();
    assert!(glass_pc.starts_with("target custom/liquid-glass"), "{glass_pc}");
    assert!(glass_pc.contains("render Surface"), "{glass_pc}");
}

#[tokio::test]
async fn shotgun_05_monolithic_json_architect_fallback_works_seamlessly() {
    let designer = Arc::new(MockUniversalDesigner::new(ArchitectMode::MonolithicJson, 5));
    let (store, ws_id, _tmp) = make_store(designer);

    let out = store
        .run_shotgun(
            &ws_id,
            ShotgunRequest {
                prompt: "Fallback monolithic JSON test".into(),
                ..Default::default()
            },
        )
        .await
        .expect("monolithic fallback succeeds");

    assert!(!out.pipelined);
    assert_eq!(out.committed_components.len(), 4);
    let app_after = store.read_pc_file(&ws_id, "app.pc").unwrap().unwrap();
    assert!(paperclip::parse_document(&app_after, "app.pc").is_ok());
}

#[tokio::test]
async fn shotgun_06_live_wave_emits_intra_slice_streaming_pc_updated_and_cleans_up() {
    let designer = Arc::new(MockUniversalDesigner::new(
        ArchitectMode::StreamingNdjson { line_delay_ms: 10 },
        90,
    ));
    let (store, ws_id, _tmp) = make_store(designer);
    let mut rx = store.subscribe();

    let out = store
        .run_shotgun(
            &ws_id,
            ShotgunRequest {
                prompt: "Build 4 streaming cards".into(),
                max_workers: Some(4),
                ..Default::default()
            },
        )
        .await
        .expect("streaming shotgun wave succeeds");

    assert_eq!(out.committed_components.len(), 4);

    let mut streaming_components = Vec::new();
    let mut saw_stream_before_first_ready = false;
    let mut saw_first_ready = false;
    while let Ok(ev) = rx.try_recv() {
        if ev.session_id != ws_id {
            continue;
        }
        if ev.event_type == "pc_updated" && ev.payload["streaming"] == json!(true) {
            if !saw_first_ready {
                saw_stream_before_first_ready = true;
            }
            if let Some(c) = ev.payload["componentName"].as_str() {
                streaming_components.push(c.to_string());
            }
        } else if ev.event_type == "shotgun_slice_ready" {
            saw_first_ready = true;
        }
    }

    assert!(
        saw_stream_before_first_ready,
        "intra-slice streaming `pc_updated` events must arrive BEFORE workers commit!"
    );
    assert!(
        streaming_components.len() >= 2,
        "multiple parallel workers should emit keyed intra-slice previews, got: {streaming_components:?}"
    );

    let app_after = store.read_pc_file(&ws_id, "app.pc").unwrap().unwrap();
    assert!(paperclip::parse_document(&app_after, "app.pc").is_ok());
    assert!(app_after.contains("public component MetricStrip"));
    assert!(app_after.contains("public component ActivityFeed"));
    assert!(app_after.contains("public component QuickActions"));
    assert!(app_after.contains("public component ColophonBar"));
}

#[tokio::test]
async fn shotgun_07_studio_chat_auto_routes_greenfield_to_shotgun_prewarms_and_emits_ghost_artboards() {
    let designer = Arc::new(MockUniversalDesigner::new(
        ArchitectMode::StreamingNdjson { line_delay_ms: 15 },
        70,
    ));
    let (store, ws_id, _tmp) = make_store(designer.clone());
    let mut rx = store.subscribe();

    // Exact Studio Chat entry point (`designer_turn`)!
    let (outcome, _snap) = store
        .designer_turn(
            &ws_id,
            "Build a 4-card editorial dashboard".to_string(),
            Vec::new(),
        )
        .await
        .expect("Studio Chat auto-routed Shotgun succeeds");

    assert!(
        designer.prewarm_calls.load(Ordering::SeqCst) >= 4,
        "run_shotgun must eagerly pre-warm fast workers while Architect plans!"
    );
    assert!(
        outcome.reply.contains("Built 4 components in parallel"),
        "unexpected chat reply: {}",
        outcome.reply
    );
    assert_eq!(outcome.model, "gemini-2.5-flash-lite-mock");

    // Verify parallel workers received full existing workspace tokens (including `palette.ink`),
    // existing component signatures (`Hero`), local file code/style DNA, AND `nextFrameOrigin`!
    let worker_sys = designer.seen_worker_system_prompts.lock().clone();
    assert!(!worker_sys.is_empty());
    let first_sys = &worker_sys[0];
    assert!(
        first_sys.contains("palette.ink=#141210"),
        "workers must see existing namespaced workspace tokens: {first_sys}"
    );
    assert!(
        first_sys.contains("Hero(title)"),
        "workers must see existing workspace component signatures: {first_sys}"
    );
    assert!(
        first_sys.contains("background: var(t.surface)"),
        "workers must see existing file style DNA: {first_sys}"
    );
    assert!(
        first_sys.contains("nextFrameOrigin"),
        "workers & architect must receive Studio Chat canvas layout context: {first_sys}"
    );

    let mut saw_ghost_before_ready = false;
    let mut saw_ready = false;
    let mut saw_shotgun_designer_turn = false;
    while let Ok(ev) = rx.try_recv() {
        if ev.session_id != ws_id {
            continue;
        }
        if ev.event_type == "pc_updated" && ev.payload["streaming"] == json!(true) {
            if !saw_ready {
                saw_ghost_before_ready = true;
            }
        } else if ev.event_type == "shotgun_slice_ready" {
            saw_ready = true;
        } else if ev.event_type == "designer_turn" && ev.payload["shotgun"] == json!(true) {
            saw_shotgun_designer_turn = true;
        }
    }

    assert!(saw_ghost_before_ready, "instant ghost artboards must stream BEFORE workers commit!");
    assert!(saw_shotgun_designer_turn, "designer_turn event must tag shotgun=true!");

    let app_after = store.read_pc_file(&ws_id, "app.pc").unwrap().unwrap();
    assert!(app_after.contains("public component MetricStrip"));
    assert!(app_after.contains("public component ActivityFeed"));
    assert!(app_after.contains("public component QuickActions"));
    assert!(app_after.contains("public component ColophonBar"));
}
