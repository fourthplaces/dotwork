//! End-to-End Shotgun Parallel Synthesis + Live Studio + External Claude Code Co-Editing Suite.
//!
//! Proves the FULL live stack against a real `axum` HTTP server (`standalone_session_router`) +
//! real `SessionStore` + concurrent `DesignerProvider`:
//! 1. True parallel worker fan-out (proved via live `AtomicUsize` concurrency peak >= 3),
//!    non-destructive token/dark-theme merge, `@frame` stamping, and live SSE/WS event stream.
//! 2. Live co-editing race: 4-worker Shotgun wave mid-flight + simultaneous Studio Designer style
//!    edit + simultaneous external Claude Code disk save -> 0 lost work, 0 revoked leases.
//! 3. Native SwiftUI target (`target: "swiftui"`) lowering parallel slices to valid SwiftUI `.pc`.
//! 4. `--plan-only` fast Architect preview mode (0 worker calls).

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

use dotwork_server::designer::{
    DesignerCapabilities, DesignerFuture, DesignerProvider, DesignerTurnInput, DesignerTurnOutput,
    TokenDeltaCallback, VisionImageInput, VisionJsonFuture, VisionTextFuture,
};
use dotwork_server::{
    standalone_session_router, AutoVisionProvider, ChannelBatchOutcome, FeedTopic, FieldPath,
    HelloProfile, HelloRequest, OpenSessionInput, Principal, SessionStore, ShotgunRequest, StateOp,
    CHANNEL_PROTOCOL_VERSION,
};
use paperclip::{Expr, MutationOp};
use serde_json::{json, Value};
use tokio::net::TcpListener;

const INITIAL_TOKENS_PC: &str = r#"target html

public token surface = #f6f2ea
public token ink = #141210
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
      color: var(t.ink)
    }
    h1 heading {
      text title
    }
  }
}
"#;

/// Deterministic concurrent mock `DesignerProvider` that tracks peak concurrent worker calls
/// to prove true parallel async fan-out (not accidental serial awaiting!).
struct MockShotgunDesigner {
    worker_delay_ms: u64,
    in_flight: Arc<AtomicUsize>,
    peak_in_flight: Arc<AtomicUsize>,
    worker_calls: Arc<AtomicUsize>,
}

impl MockShotgunDesigner {
    fn new(worker_delay_ms: u64) -> Self {
        Self {
            worker_delay_ms,
            in_flight: Arc::new(AtomicUsize::new(0)),
            peak_in_flight: Arc::new(AtomicUsize::new(0)),
            worker_calls: Arc::new(AtomicUsize::new(0)),
        }
    }
}

impl DesignerProvider for MockShotgunDesigner {
    fn capabilities(&self) -> DesignerCapabilities {
        DesignerCapabilities {
            ready: true,
            provider: "mock-shotgun".into(),
            model: "flash-lite-mock".into(),
            has_gemini: true,
            has_anthropic: false,
        }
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

    fn vision_json<'a>(
        &'a self,
        _system_prompt: &'a str,
        user_prompt: &'a str,
        _images: &'a [VisionImageInput],
    ) -> VisionJsonFuture<'a> {
        let saw_existing_hero = user_prompt.contains("Hero");
        Box::pin(async move {
            assert!(
                saw_existing_hero,
                "Architect MUST receive the Zoom-0 Live AST Map containing existing `Hero`"
            );
            Ok(json!({
                "summary": "4-slice editorial dashboard preserving existing Hero & tokens",
                "themeTokens": {
                    "surface": "#ffffff",
                    "accent": "#b83724",
                    "muted": "#6e685f"
                },
                "darkOverrides": {
                    "surface": "#141210",
                    "accent": "#e05a47"
                },
                "contracts": [],
                "slices": [
                    {
                        "name": "MetricStrip",
                        "role": "KPI summary bar",
                        "props": { "label": "Revenue", "value": "$48.2K" },
                        "variants": {},
                        "frame": [40, 400, 420, 140],
                        "brief": "Horizontal KPI card strip"
                    },
                    {
                        "name": "ActivityFeed",
                        "role": "Recent event stream",
                        "props": { "heading": "Activity" },
                        "variants": {},
                        "frame": [500, 400, 420, 260],
                        "brief": "Clean vertical activity feed card"
                    },
                    {
                        "name": "QuickActions",
                        "role": "Action toolbar",
                        "props": { "cta": "Publish" },
                        "variants": {},
                        "frame": [960, 400, 320, 140],
                        "brief": "Compact action pill row"
                    },
                    {
                        "name": "ColophonBar",
                        "role": "Editorial footer",
                        "props": { "edition": "Issue 04" },
                        "variants": {},
                        "frame": [40, 700, 640, 80],
                        "brief": "Minimal horizontal colophon footer"
                    }
                ]
            }))
        })
    }

    fn vision_text_stream<'a>(
        &'a self,
        _system_prompt: &'a str,
        user_prompt: &'a str,
        _images: &'a [VisionImageInput],
        _on_delta: TokenDeltaCallback,
    ) -> VisionTextFuture<'a> {
        let delay = self.worker_delay_ms;
        let in_flight = self.in_flight.clone();
        let peak = self.peak_in_flight.clone();
        let calls = self.worker_calls.clone();
        let prompt = user_prompt.to_string();

        Box::pin(async move {
            calls.fetch_add(1, Ordering::SeqCst);
            let cur = in_flight.fetch_add(1, Ordering::SeqCst) + 1;
            let mut prev = peak.load(Ordering::SeqCst);
            while cur > prev {
                match peak.compare_exchange(prev, cur, Ordering::SeqCst, Ordering::SeqCst) {
                    Ok(_) => break,
                    Err(p) => prev = p,
                }
            }
            if delay > 0 {
                tokio::time::sleep(Duration::from_millis(delay)).await;
            }
            in_flight.fetch_sub(1, Ordering::SeqCst);

            let html = if prompt.contains("MetricStrip") {
                r#"```html
<section class="flex flex-col gap-2 p-6 bg-[#f6f2ea] rounded-xl">
  <span class="text-xs uppercase tracking-widest text-[#6e685f]">Revenue</span>
  <h2 class="text-3xl font-semibold text-[#141210]">$48.2K</h2>
</section>
```"#
            } else if prompt.contains("ActivityFeed") {
                r#"<div class="flex flex-col gap-3 p-5 bg-[#f6f2ea] rounded-xl">
  <h3 class="text-base font-medium text-[#141210]">Activity</h3>
  <p class="text-sm text-[#6e685f]">Live AST merge verified across 4 workers.</p>
</div>"#
            } else if prompt.contains("QuickActions") {
                r#"<div class="flex flex-row items-center gap-3 p-4 bg-[#f6f2ea] rounded-lg">
  <button class="px-4 py-2 rounded-full bg-[#b83724] text-white text-sm font-medium">Publish</button>
</div>"#
            } else {
                r#"<footer class="flex flex-row items-center justify-between px-6 py-3 bg-[#f6f2ea]">
  <span class="text-xs text-[#6e685f]">Issue 04</span>
  <span class="text-xs text-[#b83724]">Dotwork Shotgun</span>
</footer>"#
            };
            Ok(html.to_string())
        })
    }
}

fn make_shotgun_store(
    designer: Arc<MockShotgunDesigner>,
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
            "id": "shotgun-e2e",
            "title": "Shotgun E2E",
            "engine": "html",
            "designs": [],
            "pcEntries": [
                { "id": "app", "path": "app.pc", "target": "html", "label": "App", "active": true },
                { "id": "tokens", "path": "tokens.pc", "target": "html", "label": "Tokens", "active": false }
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
async fn shotgun_01_live_http_parallel_fanout_streams_events_and_preserves_designer_tokens() {
    let designer = Arc::new(MockShotgunDesigner::new(40));
    let (store, ws_id, _tmp) = make_shotgun_store(designer.clone());
    let mut rx = store.subscribe();

    let app = standalone_session_router(store.clone());
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });

    let client = reqwest::Client::new();
    let resp = client
        .post(format!("http://{addr}/api/dotwork/sessions/{ws_id}/shotgun"))
        .json(&json!({
            "prompt": "Build a 4-slice editorial dashboard",
            "maxWorkers": 4
        }))
        .send()
        .await
        .expect("POST /shotgun");
    assert_eq!(resp.status(), reqwest::StatusCode::OK);
    let body: Value = resp.json().await.expect("json");
    assert_eq!(body["ok"], true);
    let committed = body["shotgun"]["committedComponents"]
        .as_array()
        .expect("committedComponents");
    assert_eq!(committed.len(), 4, "all 4 parallel slices must commit: {body}");

    // Prove TRUE parallel async execution (4 workers ran concurrently, not sequentially!)
    assert!(
        designer.peak_in_flight.load(Ordering::SeqCst) >= 3,
        "expected peak parallel workers >= 3, got {}",
        designer.peak_in_flight.load(Ordering::SeqCst)
    );

    // Existing Designer token `surface = #f6f2ea` MUST win over blueprint's `#ffffff`,
    // while brand-new blueprint tokens (`accent`, `muted`) and `dark` overrides land cleanly!
    let tokens_after = store.read_pc_file(&ws_id, "tokens.pc").unwrap().unwrap();
    assert!(
        tokens_after.contains("public token surface = #f6f2ea"),
        "Designer's existing surface token must NOT be overwritten:\n{tokens_after}"
    );
    assert!(tokens_after.contains("public token accent = #b83724"), "{tokens_after}");
    assert!(tokens_after.contains("token variant dark"), "{tokens_after}");

    // All 5 components (existing Hero + 4 parallel Shotgun slices) must exist & parse cleanly!
    let app_after = store.read_pc_file(&ws_id, "app.pc").unwrap().unwrap();
    for name in ["Hero", "MetricStrip", "ActivityFeed", "QuickActions", "ColophonBar"] {
        assert!(
            app_after.contains(&format!("public component {name}")),
            "missing `{name}` in live app.pc:\n{app_after}"
        );
    }
    assert!(paperclip::parse_document(&app_after, "app.pc").is_ok());

    // Verify live streaming events fired for Studio UI!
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
    let designer = Arc::new(MockShotgunDesigner::new(60));
    let (store, ws_id, _tmp) = make_shotgun_store(designer);

    // Studio Designer joins & holds a live lease on Hero's root padding!
    let studio_sess = store
        .join_channel(
            &ws_id,
            Principal::local_owner("p:craig"),
            &hello_req(&ws_id, "Craig"),
        )
        .expect("join designer");
    store
        .acquire_channel_lease(
            &ws_id,
            &studio_sess.session_id,
            FieldPath::parse("pc/app.pc/el/root/style/_base/padding"),
            60_000,
        )
        .expect("acquire designer lease");

    // Launch the 4-worker Shotgun wave concurrently with Studio Designer edits AND external Claude disk save!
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

    // Mid-flight (20ms into the 60ms worker wave), Designer edits Hero.root.padding -> 44px!
    tokio::time::sleep(Duration::from_millis(20)).await;
    let base_doc = paperclip::parse_document(INITIAL_APP_PC, "app.pc").unwrap();
    let hero_root_id = base_doc.components[0].render.as_ref().unwrap().id.clone();
    let designer_commit = store
        .reconcile_channel_batch(
            &ws_id,
            &studio_sess.session_id,
            "Designer adjusts Hero padding live during Shotgun wave",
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
        .expect("designer live edit");
    assert!(matches!(designer_commit, ChannelBatchOutcome::Committed { .. }));

    // Wait for all 4 Shotgun workers to complete.
    let wave_outcome = wave_handle.await.unwrap().expect("shotgun wave succeeds");
    assert_eq!(wave_outcome.committed_components.len(), 4);

    // Immediately after, external Claude Code saves a new component `ClaudeNotes` on disk!
    let current_app = store.read_pc_file(&ws_id, "app.pc").unwrap().unwrap();
    let claude_disk_pc = format!(
        "{current_app}\n\npublic component ClaudeNotes {{\n  render aside root {{\n    style {{ padding: 12px }}\n    text \"Saved from Claude Code\"\n  }}\n}}\n"
    );
    let disk_out = store
        .ingest_disk_pc_change(&ws_id, "app.pc", &claude_disk_pc, false)
        .expect("claude disk save");
    assert!(!disk_out.epoch_bumped, "Claude adding a component must NOT bump epoch!");
    assert_eq!(disk_out.revoked_lease_count, 0, "Designer lease must remain intact!");

    // Final ground truth: Designer's `padding: 44px`, ALL 4 Shotgun slices, AND Claude's `ClaudeNotes`
    // ALL coexist cleanly in valid, parseable `app.pc`!
    let final_app = store.read_pc_file(&ws_id, "app.pc").unwrap().unwrap();
    assert!(final_app.contains("padding: 44px"), "Designer live edit lost:\n{final_app}");
    for name in [
        "Hero",
        "MetricStrip",
        "ActivityFeed",
        "QuickActions",
        "ColophonBar",
        "ClaudeNotes",
    ] {
        assert!(
            final_app.contains(&format!("public component {name}")),
            "missing `{name}` after 3-way co-editing:\n{final_app}"
        );
    }
    assert!(paperclip::parse_document(&final_app, "app.pc").is_ok());
}

#[tokio::test]
async fn shotgun_03_swiftui_target_and_plan_only_mode() {
    let designer = Arc::new(MockShotgunDesigner::new(5));
    let (store, ws_id, _tmp) = make_shotgun_store(designer.clone());

    // 1. `--plan-only` returns the Architect blueprint with 0 worker LLM calls!
    let plan = store
        .run_shotgun(
            &ws_id,
            ShotgunRequest {
                prompt: "Preview iOS architecture".into(),
                target: Some("swiftui".into()),
                file: Some("ios_app.pc".into()),
                plan_only: true,
                ..Default::default()
            },
        )
        .await
        .expect("plan_only");
    assert!(plan.plan_only);
    assert_eq!(plan.blueprint.slices.len(), 4);
    assert_eq!(designer.worker_calls.load(Ordering::SeqCst), 0);

    // 2. Full SwiftUI fan-out writes valid `target swiftui` `.pc` components!
    let out = store
        .run_shotgun(
            &ws_id,
            ShotgunRequest {
                prompt: "Build native iOS SwiftUI dashboard".into(),
                target: Some("swiftui".into()),
                file: Some("ios_app.pc".into()),
                tokens_file: Some("ios_tokens.pc".into()),
                ..Default::default()
            },
        )
        .await
        .expect("swiftui shotgun");
    assert_eq!(out.target, "swiftui");
    assert_eq!(out.committed_components.len(), 4);

    let ios_pc = store.read_pc_file(&ws_id, "ios_app.pc").unwrap().unwrap();
    assert!(ios_pc.starts_with("target swiftui"), "{ios_pc}");
    let parsed = paperclip::parse_document(&ios_pc, "ios_app.pc").expect("valid swiftui .pc");
    assert_eq!(parsed.components.len(), 4);
}
