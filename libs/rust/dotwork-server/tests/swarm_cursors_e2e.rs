//! End-to-end verification of T68:
//! 1. Synthetic AI Canvas Cursor projection (`set_agent_focus_connection` from `focus.rects` & `@frame`)
//! 2. Per-worker model overrides in `ShotgunMode::SeparateVersions` + live worker cursor lifecycle
//! 3. Sequential variation chaining in `ShotgunMode::ExploreVariations` (`layout` / `style` / `creative`)
//! 4. Per-worker cooperative cancellation (`cancel_shotgun` cancels 1 worker while sibling commits cleanly)

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use dotwork_server::designer::{
    DesignerCapabilities, DesignerFuture, DesignerModelOption, DesignerProvider, DesignerTurnInput,
    DesignerTurnOutput, TokenDeltaCallback, VisionTextFuture,
};
use dotwork_server::{
    ActivityStatus, AutoVisionProvider, OpenSessionInput, ParticipantActivity, ParticipantKind,
    ParticipantPresence, SessionStore, ShotgunMode, ShotgunRequest, StudioFocus, VariationAxis,
};
use parking_lot::Mutex;
use serde_json::json;

struct SwarmMockProvider {
    recorded_calls: Arc<Mutex<Vec<(Option<String>, String)>>>,
    delay_ms_by_marker: Vec<(String, u64)>,
}

impl DesignerProvider for SwarmMockProvider {
    fn capabilities(&self) -> DesignerCapabilities {
        DesignerCapabilities {
            ready: true,
            provider: "mock-swarm".into(),
            model: "mock-smart".into(),
            fast_model: "mock-fast".into(),
            has_gemini: true,
            has_anthropic: true,
            available_models: vec![
                DesignerModelOption {
                    id: "gemini:gemini-2.5-flash".into(),
                    provider: "gemini".into(),
                    model: "gemini-2.5-flash".into(),
                    label: "Gemini 2.5 Flash".into(),
                    tier: "smart".into(),
                },
                DesignerModelOption {
                    id: "anthropic:claude-haiku-4-5".into(),
                    provider: "anthropic".into(),
                    model: "claude-haiku-4-5".into(),
                    label: "Claude Haiku 4.5".into(),
                    tier: "fast".into(),
                },
            ],
        }
    }

    fn fast_model(&self) -> String {
        "mock-fast".into()
    }

    fn turn<'a>(&'a self, _input: &'a DesignerTurnInput) -> DesignerFuture<'a> {
        Box::pin(async {
            Ok(DesignerTurnOutput {
                provider: "mock-swarm".into(),
                model: "mock-smart".into(),
                reply: "ok".into(),
                patch: Default::default(),
            })
        })
    }

    fn text_stream_with_model<'a>(
        &'a self,
        _system_prompt: &'a str,
        user_prompt: &'a str,
        model_override: Option<&'a str>,
        _fast: bool,
        on_delta: TokenDeltaCallback,
    ) -> VisionTextFuture<'a> {
        let recorded = self.recorded_calls.clone();
        let model = model_override.map(str::to_string);
        let prompt = user_prompt.to_string();
        let delay_ms = self
            .delay_ms_by_marker
            .iter()
            .find_map(|(m, ms)| prompt.contains(m).then_some(*ms))
            .unwrap_or(15);

        Box::pin(async move {
            recorded.lock().push((model.clone(), prompt.clone()));
            let tag = model.as_deref().unwrap_or("mock-fast");
            let html = format!(
                "<div class=\"flex flex-col gap-3 p-6 rounded-xl bg-surface text-ink\">\
                   <h2 class=\"text-lg font-semibold\">Card ({tag})</h2>\
                   <p class=\"text-sm\">Crafted cleanly</p>\
                 </div>"
            );
            on_delta("<div class=\"flex flex-col gap-3 p-6\">");
            tokio::time::sleep(Duration::from_millis(delay_ms)).await;
            on_delta(&html);
            Ok(html)
        })
    }
}

fn open_pc_session(store: &SessionStore, initial_pc: &str) -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT_TMP: AtomicU64 = AtomicU64::new(1);
    let seq = NEXT_TMP.fetch_add(1, Ordering::Relaxed);
    let tmp = std::env::temp_dir().join(format!(
        "dotwork-swarm-e2e-{}-{seq}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let pc_dir = tmp.join("pc");
    std::fs::create_dir_all(&pc_dir).unwrap();
    std::fs::write(
        pc_dir.join("tokens.pc"),
        "target any\npublic token surface #141519\npublic token ink #f4f4f5\n",
    )
    .unwrap();
    std::fs::write(pc_dir.join("app.pc"), initial_pc).unwrap();
    std::fs::write(
        tmp.join("project.json"),
        serde_json::to_string_pretty(&json!({
            "format": "dotwork.project",
            "version": 1,
            "id": "swarm-e2e",
            "title": "SwarmE2E",
            "engine": "html",
            "designs": [],
            "pcEntries": [
                { "id": "app", "path": "app.pc", "target": "html", "label": "App", "active": true },
                { "id": "tokens", "path": "tokens.pc", "target": "any", "label": "Tokens", "active": false }
            ]
        }))
        .unwrap(),
    )
    .unwrap();

    let (sid, _rev, _snap) = store
        .open_session(OpenSessionInput {
            source_path: Some(tmp),
            title: Some("SwarmE2E".into()),
            ..Default::default()
        })
        .expect("open session");
    sid
}

#[tokio::test]
async fn agent_focus_projects_synthetic_canvas_cursor_from_rects_and_frame() {
    let provider = Arc::new(SwarmMockProvider {
        recorded_calls: Arc::new(Mutex::new(Vec::new())),
        delay_ms_by_marker: Vec::new(),
    });
    let store = SessionStore::new(provider, AutoVisionProvider::disabled(), false);
    let sid = open_pc_session(
        &store,
        "target html\n\
         /** @frame(x: 100, y: 200, width: 400, height: 300) */\n\
         public component HeroCard { render div root { text \"Hello\" } }\n",
    );

    // 1. Without Studio `rects`, cursor resolves from `@frame(x: 100, y: 200, width: 400, height: 300)`.
    store.set_agent_focus_connection(
        &sid,
        "agent:cursor-test",
        Some("conn-1"),
        "Test Agent",
        Some("app.pc".into()),
        Some("HeroCard".into()),
        Some("HeroCard".into()),
        ParticipantActivity {
            status: ActivityStatus::Inspecting,
            label: Some("Inspecting HeroCard".into()),
            target_scope: Some("HeroCard".into()),
        },
        Some(30_000),
    );
    let awareness = store.awareness(&sid).unwrap();
    let agent = awareness
        .iter()
        .find(|p| p.id == "agent:cursor-test")
        .expect("agent presence");
    let pt = agent.focus.as_ref().and_then(|f| f.cursor).expect("cursor from @frame");
    assert!((pt[0] - 300.0).abs() < 0.01, "expected x=300, got {pt:?}");
    assert!((pt[1] - 266.0).abs() < 0.01, "expected y=266, got {pt:?}");

    // 2. When Studio reports live `rects`, `rects[target_id]` takes priority.
    let mut rects = BTreeMap::new();
    rects.insert(
        "HeroCard".to_string(),
        json!({ "x": 500.0, "y": 400.0, "w": 200.0, "h": 100.0 }),
    );
    store
        .update_presence(
            &sid,
            ParticipantPresence {
                id: "human:1".into(),
                connection_id: Some("h1".into()),
                kind: ParticipantKind::Human,
                name: "Designer".into(),
                focus: Some(StudioFocus {
                    rects,
                    ..Default::default()
                }),
                activity: None,
                updated_at_ms: 0,
                ttl_ms: None,
            },
            None,
        )
        .unwrap();

    store.set_agent_focus_connection(
        &sid,
        "agent:cursor-test",
        Some("conn-1"),
        "Test Agent",
        Some("app.pc".into()),
        Some("HeroCard".into()),
        Some("HeroCard".into()),
        ParticipantActivity {
            status: ActivityStatus::Editing,
            label: Some("Editing HeroCard".into()),
            target_scope: Some("HeroCard".into()),
        },
        Some(30_000),
    );
    let awareness2 = store.awareness(&sid).unwrap();
    let agent2 = awareness2
        .iter()
        .find(|p| p.id == "agent:cursor-test")
        .expect("agent presence");
    let pt2 = agent2.focus.as_ref().and_then(|f| f.cursor).expect("cursor from rects");
    assert!((pt2[0] - 600.0).abs() < 0.01, "expected x=600, got {pt2:?}");
    assert!((pt2[1] - 425.0).abs() < 0.01, "expected y=425, got {pt2:?}");
}

#[tokio::test]
async fn separate_versions_routes_per_worker_models_and_cleans_up_cursors() {
    let recorded = Arc::new(Mutex::new(Vec::new()));
    let provider = Arc::new(SwarmMockProvider {
        recorded_calls: recorded.clone(),
        delay_ms_by_marker: Vec::new(),
    });
    let store = SessionStore::new(provider, AutoVisionProvider::disabled(), false);
    let sid = open_pc_session(&store, "target html\n");

    let mut events_rx = store.subscribe();
    let outcome = store
        .run_shotgun(
            &sid,
            ShotgunRequest {
                prompt: "Build a pricing card".into(),
                mode: ShotgunMode::SeparateVersions,
                max_workers: Some(2),
                worker_models: vec![
                    "gemini:gemini-2.5-flash".into(),
                    "anthropic:claude-haiku-4-5".into(),
                ],
                experiment_bold: true,
                ..Default::default()
            },
        )
        .await
        .expect("separate_versions shotgun succeeds");

    assert_eq!(outcome.mode, ShotgunMode::SeparateVersions);
    assert_eq!(outcome.committed_components.len(), 2);
    assert_eq!(outcome.slices.len(), 2);

    // Verify per-worker model routing reached DesignerProvider::text_stream_with_model.
    let seen_models: Vec<Option<String>> = recorded.lock().iter().map(|(m, _)| m.clone()).collect();
    assert!(seen_models.contains(&Some("gemini:gemini-2.5-flash".into())));
    assert!(seen_models.contains(&Some("anthropic:claude-haiku-4-5".into())));

    // Verify live worker cursors were cleaned up by RAII drop guards upon completion.
    let residual_workers: Vec<_> = store
        .awareness(&sid)
        .unwrap()
        .into_iter()
        .filter(|p| p.id.starts_with("agent:shotgun-worker-"))
        .collect();
    assert!(
        residual_workers.is_empty(),
        "expected 0 lingering worker cursors, got {residual_workers:?}"
    );

    // Verify structured worker lifecycle events emitted.
    let mut saw_worker_started = 0usize;
    let mut saw_presence_cursor = false;
    while let Ok(ev) = events_rx.try_recv() {
        if ev.event_type == "shotgun_worker_started" {
            saw_worker_started += 1;
        }
        if ev.event_type == "presence_changed" {
            if let Some(arr) = ev.payload.get("participants").and_then(|v| v.as_array()) {
                if arr.iter().any(|p| {
                    p.get("id")
                        .and_then(|v| v.as_str())
                        .is_some_and(|id| id.starts_with("agent:shotgun-worker-"))
                        && p.pointer("/focus/cursor").is_some_and(|c| c.is_array())
                }) {
                    saw_presence_cursor = true;
                }
            }
        }
    }
    assert_eq!(saw_worker_started, 2);
    assert!(saw_presence_cursor, "expected live worker cursor presence during swarm run");
}

#[tokio::test]
async fn explore_variations_chains_previous_source_with_axis_guidance() {
    let recorded = Arc::new(Mutex::new(Vec::new()));
    let provider = Arc::new(SwarmMockProvider {
        recorded_calls: recorded.clone(),
        delay_ms_by_marker: Vec::new(),
    });
    let store = SessionStore::new(provider, AutoVisionProvider::disabled(), false);
    let sid = open_pc_session(&store, "target html\n");

    let outcome = store
        .run_shotgun(
            &sid,
            ShotgunRequest {
                prompt: "Signup card".into(),
                mode: ShotgunMode::ExploreVariations,
                max_workers: Some(2),
                variation_axis: VariationAxis::Style,
                ..Default::default()
            },
        )
        .await
        .expect("explore_variations succeeds");

    assert_eq!(outcome.mode, ShotgunMode::ExploreVariations);
    assert_eq!(outcome.committed_components.len(), 2);
    let calls = recorded.lock();
    assert_eq!(calls.len(), 2);
    assert!(
        calls[1].1.contains("axis: Style") && calls[1].1.contains("Previous result"),
        "expected variation 2 to include Style axis and prior .pc source, got: {}",
        calls[1].1
    );
}

#[tokio::test]
async fn cancel_single_worker_stops_only_that_worker_while_sibling_commits() {
    let recorded = Arc::new(Mutex::new(Vec::new()));
    let provider = Arc::new(SwarmMockProvider {
        recorded_calls: recorded.clone(),
        delay_ms_by_marker: vec![
            ("Agent 1 of 2".into(), 2500),
            ("Agent 2 of 2".into(), 60),
        ],
    });
    let store = SessionStore::new(provider, AutoVisionProvider::disabled(), false);
    let sid = open_pc_session(&store, "target html\n");

    let mut events_rx = store.subscribe();
    let store_run = store.clone();
    let sid_run = sid.clone();
    let run_handle = tokio::spawn(async move {
        store_run
            .run_shotgun(
                &sid_run,
                ShotgunRequest {
                    prompt: "Dashboard widget".into(),
                    mode: ShotgunMode::SeparateVersions,
                    max_workers: Some(2),
                    ..Default::default()
                },
            )
            .await
    });

    // Wait until worker-0 announces start, then cancel ONLY worker-0.
    let mut target_run_id: Option<String> = None;
    let deadline = tokio::time::Instant::now() + Duration::from_secs(3);
    while tokio::time::Instant::now() < deadline {
        if let Ok(Ok(ev)) =
            tokio::time::timeout(Duration::from_millis(200), events_rx.recv()).await
        {
            if ev.event_type == "shotgun_worker_started"
                && ev.payload.get("workerId").and_then(|v| v.as_str()) == Some("worker-0")
            {
                target_run_id = ev
                    .payload
                    .get("runId")
                    .and_then(|v| v.as_str())
                    .map(str::to_string);
                break;
            }
        }
    }
    let rid = target_run_id.expect("worker-0 should start");
    let cancel_res = store
        .cancel_shotgun(&sid, Some(&rid), Some("worker-0"))
        .expect("cancel single worker");
    assert_eq!(cancel_res["cancelled"], json!(true));
    assert_eq!(cancel_res["scope"], json!("worker"));

    let outcome = run_handle
        .await
        .expect("join")
        .expect("shotgun completes cleanly");
    let w0 = outcome
        .slices
        .iter()
        .find(|s| s.worker_id.as_deref() == Some("worker-0"))
        .expect("worker-0 outcome");
    let w1 = outcome
        .slices
        .iter()
        .find(|s| s.worker_id.as_deref() == Some("worker-1"))
        .expect("worker-1 outcome");
    assert_eq!(w0.status, "cancelled");
    assert_eq!(w1.status, "committed");
    assert_eq!(outcome.committed_components.len(), 1);
}

#[tokio::test]
async fn mcp_upsert_ui_slices_auto_places_colliding_frames_and_projects_distinct_worker_cursors() {
    let provider = Arc::new(SwarmMockProvider {
        recorded_calls: Arc::new(Mutex::new(Vec::new())),
        delay_ms_by_marker: Vec::new(),
    });
    let store = SessionStore::new(provider, AutoVisionProvider::disabled(), false);
    let sid = open_pc_session(&store, "target html\n");

    // Two multiplexed subagents over the SAME MCP connection submit identical colliding frames `[40, 40, 400, 300]`.
    let call_a = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "tools/call",
        "params": {
            "name": "dotwork_upsert_ui_slices",
            "arguments": {
                "sessionId": sid,
                "workerName": "Hero Agent",
                "slices": [{
                    "name": "HeroBanner",
                    "source": { "dialect": "html", "source": "<div class=\"p-6 bg-surface text-ink\">Hero</div>" },
                    "frame": [40, 40, 400, 300]
                }]
            }
        }
    });
    let call_b = json!({
        "jsonrpc": "2.0",
        "id": 2,
        "method": "tools/call",
        "params": {
            "name": "dotwork_upsert_ui_slices",
            "arguments": {
                "sessionId": sid,
                "workerName": "Pricing Agent",
                "slices": [{
                    "name": "PricingTable",
                    "source": { "dialect": "html", "source": "<div class=\"p-6 bg-surface text-ink\">Pricing</div>" },
                    "frame": [40, 40, 400, 300]
                }]
            }
        }
    });

    let rep_a = dotwork_server::mcp::handle_rpc_with_proxy_and_window(
        store.clone(),
        Some("Antigravity"),
        Some("shared-stdio-conn"),
        None,
        None,
        call_a,
    )
    .await;
    let rep_b = dotwork_server::mcp::handle_rpc_with_proxy_and_window(
        store.clone(),
        Some("Antigravity"),
        Some("shared-stdio-conn"),
        None,
        None,
        call_b,
    )
    .await;

    let data_a: serde_json::Value =
        serde_json::from_str(rep_a["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
    let data_b: serde_json::Value =
        serde_json::from_str(rep_b["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(data_a["slices"][0]["status"], json!("committed"));
    assert_eq!(data_b["slices"][0]["status"], json!("committed"));

    // Verify Layer 2 automatically shifted PricingTable's frame so it never overlaps HeroBanner!
    let fa = data_a["slices"][0]["frame"].as_array().expect("frame A");
    let fb = data_b["slices"][0]["frame"].as_array().expect("frame B");
    let ax = fa[0].as_f64().unwrap();
    let aw = fa[2].as_f64().unwrap();
    let bx = fb[0].as_f64().unwrap();
    assert!(
        bx >= ax + aw + 48.0,
        "expected PricingTable frame x={bx} to clear HeroBanner (x={ax}, w={aw}) with 48px gutter"
    );

    // Verify both multiplexed subagents received distinct live canvas cursors!
    let awareness = store.awareness(&sid).unwrap();
    let hero_cursor = awareness
        .iter()
        .find(|p| p.name == "Hero Agent")
        .and_then(|p| p.focus.as_ref())
        .and_then(|f| f.cursor)
        .expect("Hero Agent cursor");
    let pricing_cursor = awareness
        .iter()
        .find(|p| p.name == "Pricing Agent")
        .and_then(|p| p.focus.as_ref())
        .and_then(|f| f.cursor)
        .expect("Pricing Agent cursor");
    assert!(
        (pricing_cursor[0] - hero_cursor[0]).abs() >= 400.0,
        "expected distinct cursor x positions: hero={hero_cursor:?}, pricing={pricing_cursor:?}"
    );
}

#[tokio::test]
async fn unified_roster_holds_humans_and_ai_agents_under_one_participation_model() {
    use dotwork_server::{HelloProfile, HelloRequest, Principal};

    let provider = Arc::new(SwarmMockProvider {
        recorded_calls: Arc::new(Mutex::new(Vec::new())),
        delay_ms_by_marker: Vec::new(),
    });
    let store = SessionStore::new(provider, AutoVisionProvider::disabled(), false);
    let sid = open_pc_session(
        &store,
        "target html\n\
         /** @frame(x: 120, y: 120, width: 320, height: 240) */\n\
         public component Card { render div root { text \"Hi\" } }\n",
    );

    // 1. A human designer friend joins via WorkspaceChannel (`kind: Human`).
    let welcome = store
        .join_channel(
            &sid,
            Principal::local_owner("p:friend"),
            &HelloRequest {
                protocol_version: 1,
                workspace_id: sid.clone(),
                resume_token: None,
                profile: HelloProfile {
                    name: "Maya".into(),
                    kind: Some(ParticipantKind::Human),
                    capabilities: vec!["ui".into()],
                    ..Default::default()
                },
                topics: Vec::new(),
                cursors: BTreeMap::new(),
                stateless: false,
            },
        )
        .expect("human joins channel");
    assert!(welcome
        .roster
        .iter()
        .any(|p| p.name == "Maya" && p.kind == ParticipantKind::Human));

    // 2. An AI agent joins the EXACT same roster with `kind: Agent` via cursor presence.
    store.set_agent_focus_connection(
        &sid,
        "agent:design-copilot",
        Some("mcp-1"),
        "Design Copilot",
        Some("app.pc".into()),
        Some("Card".into()),
        Some("Card".into()),
        ParticipantActivity {
            status: ActivityStatus::Editing,
            label: Some("Refining Card".into()),
            target_scope: Some("Card".into()),
        },
        Some(30_000),
    );

    // Both Maya (Human) and Design Copilot (Agent) live in the SAME `SessionRoster`!
    let roster = store.list_channel_roster(&sid).expect("unified roster");
    let maya = roster
        .iter()
        .find(|p| p.name == "Maya")
        .expect("Maya in unified roster");
    let ai = roster
        .iter()
        .find(|p| p.name == "Design Copilot")
        .expect("Design Copilot in unified roster");
    assert_eq!(maya.kind, ParticipantKind::Human);
    assert_eq!(ai.kind, ParticipantKind::Agent);
    assert!(
        ai.presence
            .as_ref()
            .and_then(|f| f.cursor.as_ref())
            .is_some(),
        "AI participant shares VolatilePresenceFrame cursor in SessionRoster"
    );

    // And `observe().awareness` projects directly from that single roster with zero duplicates.
    let obs = store.observe(&sid).expect("observe");
    assert_eq!(obs.awareness.len(), 2);
    assert!(obs
        .awareness
        .iter()
        .any(|p| p.name == "Maya" && p.kind == ParticipantKind::Human));
    assert!(obs
        .awareness
        .iter()
        .any(|p| p.name == "Design Copilot" && p.kind == ParticipantKind::Agent));
}
