use std::path::PathBuf;

use dotwork_server::grpc::pb::dotwork_session_service_client::DotworkSessionServiceClient;
use dotwork_server::grpc::pb::{
    CommandRequest, Empty, ExportDotworkRequest, ImportDotworkRequest, OpenSessionRequest, SessionIdRequest,
};
use dotwork_server::mcp;
use dotwork_server::{
    AutoVisionProvider, GrpcSessionServer, LlmDesignerProvider, OpenSessionInput, SessionStore,
};
use serde_json::{json, Value};
use tokio::net::TcpListener;
use tokio_stream::wrappers::TcpListenerStream;
use tokio_stream::StreamExt;

fn currents_dir() -> PathBuf {
    PathBuf::from(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../libs/render-host/assets/modules/currents-wgsl"
    ))
}

#[tokio::test]
async fn grpc_session_lifecycle_export_import_dotwork_and_dotproj_roundtrip() {
    let store = SessionStore::new(LlmDesignerProvider::from_env(), AutoVisionProvider::from_env(), true);

    // Start real gRPC server on an ephemeral loopback port.
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("addr");
    let incoming = TcpListenerStream::new(listener);
    let svc = GrpcSessionServer::new(store.clone()).into_service();
    let server_task = tokio::spawn(async move {
        let _ = tonic::transport::Server::builder()
            .add_service(svc)
            .serve_with_incoming(incoming)
            .await;
    });

    let mut client = DotworkSessionServiceClient::connect(format!("http://{addr}"))
        .await
        .expect("grpc connect");

    // 1. Capabilities check
    let caps_reply = client.get_capabilities(Empty {}).await.expect("caps").into_inner();
    let caps: Value = serde_json::from_str(&caps_reply.capabilities_json).expect("caps json");
    assert_eq!(caps["grpc"], true);
    assert_eq!(caps["mcp"], true);
    if cfg!(target_os = "macos") {
        assert_eq!(caps["vision"]["coremlAvailable"], true);
    }

    // 2. Open Session from currents-wgsl
    let opened = client
        .open_session(OpenSessionRequest {
            title: "Currents Studio".to_string(),
            source_path: currents_dir().display().to_string(),
            ..Default::default()
        })
        .await
        .expect("open")
        .into_inner();
    assert!(opened.ok, "{}", opened.error);
    let sid = opened.session_id.clone();
    assert!(!sid.is_empty());

    // 3. Subscribe to live gRPC event stream
    let mut events = client
        .subscribe_events(SessionIdRequest { session_id: sid.clone() })
        .await
        .expect("subscribe")
        .into_inner();

    // 4. Mutate a dial via DispatchCommand
    let updated = client
        .dispatch_command(CommandRequest {
            session_id: sid.clone(),
            command: "params.set".to_string(),
            params_json: json!({ "values": { "wake": 0.21 } }).to_string(),
            origin: "designer".to_string(),
            expected_rev: opened.rev,
        })
        .await
        .expect("dispatch")
        .into_inner();
    assert!(updated.ok, "{}", updated.error);
    assert_eq!(updated.rev, opened.rev + 1);

    let ev = tokio::time::timeout(std::time::Duration::from_secs(2), events.next())
        .await
        .expect("event timeout")
        .expect("event stream item")
        .expect("event ok");
    assert_eq!(ev.event_type, "command_applied");
    assert_eq!(ev.rev, updated.rev);

    // 5. Export portable .dotwork bundle with tuned param baked in
    let exported = client
        .export_dotwork(ExportDotworkRequest {
            session_id: sid.clone(),
            design_id: String::new(),
            targets: vec!["web".to_string(), "ios".to_string()],
        })
        .await
        .expect("export")
        .into_inner();
    assert!(exported.ok, "{}", exported.error);
    assert!(exported.filename.ends_with(".dotwork"));
    assert!(exported.dotwork_bytes.len() > 1_000);

    // 6. Drag-and-drop that exported .dotwork into a fresh session via ImportDotwork!
    let fresh = client
        .open_session(OpenSessionRequest {
            title: "Fresh Project".to_string(),
            ..Default::default()
        })
        .await
        .expect("open fresh")
        .into_inner();
    assert!(fresh.ok);

    let imported = client
        .import_dotwork(ImportDotworkRequest {
            session_id: fresh.session_id.clone(),
            dotwork_bytes: exported.dotwork_bytes.clone(),
            filename: exported.filename.clone(),
            activate: true,
        })
        .await
        .expect("import")
        .into_inner();
    assert!(imported.ok, "{}", imported.error);
    let snap: Value = serde_json::from_str(&imported.snapshot_json).expect("snap json");
    assert_eq!(snap["designs"].as_array().unwrap().len(), 1);
    assert_eq!(snap["activeDesign"]["params"]["wake"], json!(0.21));

    // 7. Save entire session as .dotproj ZIP and re-open into a brand-new session!
    let dotproj_bytes = store
        .export_dotproj(&fresh.session_id, Some(vec![0x89, b'P', b'N', b'G']))
        .expect("export dotproj");
    let (_, _, reopened_snap) = store
        .open_session(OpenSessionInput {
            dotproj_bytes: Some(dotproj_bytes),
            ..Default::default()
        })
        .expect("reopen dotproj");
    assert_eq!(reopened_snap["title"], "Fresh Project");
    assert_eq!(reopened_snap["designs"].as_array().unwrap().len(), 1);
    assert_eq!(reopened_snap["activeDesign"]["params"]["wake"], json!(0.21));

    // 8. MCP JSON-RPC 2.0 end-to-end check on live session
    let init = mcp::handle_rpc(store.clone(), json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize" })).await;
    assert_eq!(init["result"]["serverInfo"]["name"], "dotwork-server");

    let list = mcp::handle_rpc(store.clone(), json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list" })).await;
    assert!(list["result"]["tools"].as_array().unwrap().len() >= 8);

    let call = mcp::handle_rpc(
        store.clone(),
        json!({
            "jsonrpc": "2.0",
            "id": 3,
            "method": "tools/call",
            "params": {
                "name": "session_set_params",
                "arguments": { "sessionId": sid, "values": { "lines": 136 } }
            }
        }),
    )
    .await;
    assert_eq!(call["result"]["isError"], false, "{call}");
    let (_, after_mcp) = store.snapshot(&sid).expect("snap after mcp");
    assert_eq!(after_mcp["activeDesign"]["params"]["lines"], json!(136));

    server_task.abort();
}

#[test]
fn embedded_session_server_spawns_and_stops_cleanly() {
    let mut server = dotwork_server::EmbeddedSessionServer::from_env().expect("spawn embedded");
    assert!(server.http_base().starts_with("http://127.0.0.1:"));
    assert!(server.mcp_url().ends_with("/mcp"));
    assert_eq!(server.grpc_addr().ip(), std::net::Ipv4Addr::LOCALHOST);

    let (sid, rev, snap) = server
        .store()
        .open_session(dotwork_server::OpenSessionInput {
            title: Some("Embedded Smoke".to_string()),
            engine: Some("render-module".to_string()),
            render_module_id: Some("currents-wgsl".to_string()),
            ..Default::default()
        })
        .expect("open session");
    assert_eq!(rev, 1);
    assert_eq!(snap["engine"].as_str(), Some("render-module"));
    assert_eq!(snap["renderModuleId"].as_str(), Some("currents-wgsl"));
    assert!(server.session_endpoint(&sid).ends_with(&format!("/api/dotwork/sessions/{sid}")));

    // Round-trip .dotproj preserves explicit engine & renderModuleId
    let bytes = server.store().export_dotproj(&sid, None).expect("export dotproj");
    let archive = dotwork_server::DotprojArchive::from_bytes(&bytes).expect("read dotproj");
    assert_eq!(archive.manifest.engine.as_deref(), Some("render-module"));
    assert_eq!(archive.manifest.render_module_id.as_deref(), Some("currents-wgsl"));

    server.stop();
}

#[tokio::test]
async fn mcp_live_eyes_motion_filmstrip_locks_and_staged_variations() {
    use base64::Engine as _;
    use dotwork_server::{
        CapturedFrame, CaptureOutput, CapturePlan, FrameRenderer, OpenSessionInput,
        SessionStore,
    };
    use image::{DynamicImage, ImageFormat, Rgba, RgbaImage};
    use std::io::Cursor;

    fn solid_png(rgb: [u8; 3]) -> Vec<u8> {
        let img = RgbaImage::from_pixel(64, 48, Rgba([rgb[0], rgb[1], rgb[2], 255]));
        let mut out = Vec::new();
        DynamicImage::ImageRgba8(img)
            .write_to(&mut Cursor::new(&mut out), ImageFormat::Png)
            .unwrap();
        out
    }

    // Pluggable remote/headless renderer proves the generalized FrameRenderer seam works with zero browser attached!
    struct FakeHeadlessRenderer;
    impl FrameRenderer for FakeHeadlessRenderer {
        fn capture<'a>(
            &'a self,
            _session_id: &'a str,
            plan: &'a CapturePlan,
        ) -> dotwork_server::observe::CaptureFuture<'a> {
            Box::pin(async move {
                let frames = match plan {
                    CapturePlan::Filmstrip { times, .. } => times
                        .iter()
                        .enumerate()
                        .map(|(i, t)| CapturedFrame {
                            label: format!("t={t:.2}s"),
                            png_bytes: solid_png([
                                (i as u8).wrapping_mul(50).wrapping_add(20),
                                (i as u8).wrapping_mul(50).wrapping_add(40),
                                120,
                            ]),
                        })
                        .collect(),
                    _ => vec![CapturedFrame {
                        label: "single".into(),
                        png_bytes: solid_png([90, 60, 180]),
                    }],
                };
                let (sheet, metrics) = dotwork_server::stitch_contact_sheet(&frames, 240)?;
                Ok(CaptureOutput {
                    frames,
                    contact_sheet_png: Some(sheet),
                    metrics: Some(metrics),
                    source: "headless-test".into(),
                })
            })
        }
    }

    let store = SessionStore::with_renderer(
        LlmDesignerProvider::from_env(),
        AutoVisionProvider::from_env(),
        Some(std::sync::Arc::new(FakeHeadlessRenderer)),
        false,
    );
    let (sid, _, _) = store
        .open_session(OpenSessionInput {
            title: Some("Currents Remote".into()),
            source_path: Some(currents_dir()),
            ..Default::default()
        })
        .expect("open session");

    // 1. Studio syncs live selection + locked param (`lines`) + preview PNG
    let preview_b64 = base64::engine::general_purpose::STANDARD.encode(solid_png([30, 20, 50]));
    store
        .dispatch_command(
            &sid,
            "context.sync",
            &json!({
                "focus": {
                    "activeCanvasId": "c1",
                    "activeCanvasTitle": "Currents Classic",
                    "selectedLayerId": "ball",
                    "selectedLayerName": "Chrome Sphere",
                    "activeTab": "design",
                    "lockedParams": ["lines"]
                },
                "previewPngBase64": preview_b64
            }),
            "designer",
            None,
        )
        .expect("context.sync");

    // 2. MCP `session_observe` returns live focus AND native multimodal `image` block!
    let obs = mcp::handle_rpc(
        store.clone(),
        json!({
            "jsonrpc": "2.0",
            "id": 10,
            "method": "tools/call",
            "params": { "name": "session_observe", "arguments": { "sessionId": sid } }
        }),
    )
    .await;
    assert_eq!(obs["result"]["isError"], false, "{obs}");
    let blocks = obs["result"]["content"].as_array().unwrap();
    assert_eq!(blocks.len(), 2, "expected text + image blocks");
    assert_eq!(blocks[1]["type"], "image");
    assert_eq!(blocks[1]["mimeType"], "image/png");
    let obs_json: serde_json::Value = serde_json::from_str(blocks[0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(obs_json["focus"]["selectedLayerName"], "Chrome Sphere");
    assert_eq!(obs_json["focus"]["lockedParams"][0], "lines");

    // 3. MCP `session_watch_motion` uses pluggable FrameRenderer -> returns filmstrip PNG + MotionMetrics!
    let watch = mcp::handle_rpc(
        store.clone(),
        json!({
            "jsonrpc": "2.0",
            "id": 11,
            "method": "tools/call",
            "params": {
                "name": "session_watch_motion",
                "arguments": { "sessionId": sid, "times": [0.0, 0.5, 1.0] }
            }
        }),
    )
    .await;
    assert_eq!(watch["result"]["isError"], false, "{watch}");
    let w_blocks = watch["result"]["content"].as_array().unwrap();
    assert_eq!(w_blocks[1]["type"], "image");
    let w_meta: serde_json::Value = serde_json::from_str(w_blocks[0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(w_meta["source"], "headless-test");
    assert_eq!(w_meta["metrics"]["frameCount"], 3);
    assert!(w_meta["metrics"]["maxDelta"].as_f64().unwrap() > 0.05);

    // 4. MCP `session_propose_variations` stages non-destructively AND mechanically strips locked `lines`!
    let prop = mcp::handle_rpc(
        store.clone(),
        json!({
            "jsonrpc": "2.0",
            "id": 12,
            "method": "tools/call",
            "params": {
                "name": "session_propose_variations",
                "arguments": {
                    "sessionId": sid,
                    "variations": [
                        {
                            "id": "v-warm",
                            "label": "Warm Amber",
                            "rationale": "Richer sunset wake",
                            "patch": { "setParams": { "lines": 999, "wake": 0.42 } }
                        },
                        {
                            "id": "v-calm",
                            "label": "Calm Glass",
                            "rationale": "Softer swirl",
                            "patch": { "setParams": { "wake": 0.08 } }
                        }
                    ]
                }
            }
        }),
    )
    .await;
    assert_eq!(prop["result"]["isError"], false, "{prop}");
    let (_, before_apply) = store.snapshot(&sid).unwrap();
    assert!(before_apply["activeDesign"]["params"].get("wake").is_none(), "propose must not mutate live params");
    assert_eq!(before_apply["staging"]["proposals"].as_array().unwrap().len(), 2);

    // 5. User approves `v-warm` -> `wake` applies, locked `lines` stays untouched!
    let apply = mcp::handle_rpc(
        store.clone(),
        json!({
            "jsonrpc": "2.0",
            "id": 13,
            "method": "tools/call",
            "params": {
                "name": "session_apply_variation",
                "arguments": { "sessionId": sid, "variationId": "v-warm" }
            }
        }),
    )
    .await;
    assert_eq!(apply["result"]["isError"], false, "{apply}");
    let (_, after_apply) = store.snapshot(&sid).unwrap();
    assert_eq!(after_apply["activeDesign"]["params"]["wake"], json!(0.42));
    assert!(after_apply["activeDesign"]["params"].get("lines").is_none(), "locked param must not be mutated by AI");
    assert!(after_apply["staging"]["proposals"].as_array().unwrap().is_empty());

    // 6. MCP `resources/list`, `resources/read`, and `prompts/list` work cleanly!
    let res_list = mcp::handle_rpc(
        store.clone(),
        json!({ "jsonrpc": "2.0", "id": 14, "method": "resources/list", "params": {} }),
    )
    .await;
    assert!(res_list["result"]["resources"].as_array().unwrap().len() >= 2);
    let prompts = mcp::handle_rpc(
        store.clone(),
        json!({ "jsonrpc": "2.0", "id": 15, "method": "prompts/list", "params": {} }),
    )
    .await;
    assert!(prompts["result"]["prompts"].as_array().unwrap().len() >= 3);

    // 7. Unified `session_export` MCP tool produces Portable HTML, looping GIF, SVG Glyph, and MOV!
    let html_exp = mcp::handle_rpc(
        store.clone(),
        json!({
            "jsonrpc": "2.0",
            "id": 16,
            "method": "tools/call",
            "params": { "name": "session_export", "arguments": { "sessionId": sid, "format": "portable-html" } }
        }),
    )
    .await;
    assert_eq!(html_exp["result"]["isError"], false, "{html_exp}");
    let html_meta: Value = serde_json::from_str(html_exp["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
    assert!(html_meta["filename"].as_str().unwrap().ends_with(".html"));
    assert!(html_meta["bytes"].as_u64().unwrap() > 1000);

    let gif_exp = mcp::handle_rpc(
        store.clone(),
        json!({
            "jsonrpc": "2.0",
            "id": 17,
            "method": "tools/call",
            "params": {
                "name": "session_export",
                "arguments": { "sessionId": sid, "format": "gif", "durationSecs": 0.5, "fps": 10, "loopMode": "crossfade" }
            }
        }),
    )
    .await;
    assert_eq!(gif_exp["result"]["isError"], false, "{gif_exp}");
    let gif_meta: Value = serde_json::from_str(gif_exp["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(gif_meta["frameCount"], 5);

    let glyph_exp = mcp::handle_rpc(
        store.clone(),
        json!({
            "jsonrpc": "2.0",
            "id": 18,
            "method": "tools/call",
            "params": { "name": "session_export", "arguments": { "sessionId": sid, "format": "svg-glyph" } }
        }),
    )
    .await;
    assert_eq!(glyph_exp["result"]["isError"], false, "{glyph_exp}");
}

#[tokio::test]
async fn collaborator_awareness_tracks_humans_and_mcp_agents_silently() {
    let store = SessionStore::new(
        LlmDesignerProvider::from_env(),
        AutoVisionProvider::from_env(),
        false,
    );
    let (sid, rev0, _) = store
        .open_session(OpenSessionInput {
            source_path: Some(currents_dir()),
            ..Default::default()
        })
        .expect("open session");

    // 1. Human publishes presence via silent `presence.update` (must NOT bump rev).
    let (rev1, snap1) = store
        .dispatch_command(
            &sid,
            "presence.update",
            &json!({
                "id": "ws:human-1",
                "kind": "human",
                "name": "Craig",
                "focus": {
                    "selectedLayerId": "layer-lines",
                    "selectedLayerName": "Currents Lines",
                    "activeStateLabel": "Midnight",
                    "playback": { "playing": false, "timeSecs": 1.25 },
                    "lockedParams": ["lines"]
                }
            }),
            "designer",
            None,
        )
        .expect("presence.update");
    assert_eq!(rev1, rev0, "ephemeral presence must never bump document rev");
    assert_eq!(snap1["focus"]["selectedLayerName"], "Currents Lines");
    assert_eq!(snap1["focus"]["activeStateLabel"], "Midnight");
    assert_eq!(snap1["focus"]["playback"]["playing"], false);
    assert_eq!(snap1["awareness"].as_array().unwrap().len(), 1);

    // 2. External MCP agent observes -> publishes its own `mcp:claude` presence alongside human!
    let obs_rpc = mcp::handle_rpc(
        store.clone(),
        json!({
            "jsonrpc": "2.0",
            "id": 101,
            "method": "tools/call",
            "params": {
                "name": "session_observe",
                "arguments": { "sessionId": sid, "includeImage": false, "clientName": "Claude" }
            }
        }),
    )
    .await;
    assert_eq!(obs_rpc["result"]["isError"], false, "{obs_rpc}");
    let obs_json: Value =
        serde_json::from_str(obs_rpc["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
    let participants = obs_json["awareness"].as_array().unwrap();
    assert_eq!(participants.len(), 2, "human + Claude MCP agent both present: {obs_json}");
    assert!(participants.iter().any(|p| p["id"] == "ws:human-1" && p["kind"] == "human"));
    assert!(participants
        .iter()
        .any(|p| p["id"] == "mcp:claude" && p["activity"]["status"] == "observing"));

    // 3. Removing participant clears it without touching rev.
    store.remove_presence(&sid, "mcp:claude");
    let remaining = store.awareness(&sid).unwrap();
    assert_eq!(remaining.len(), 1);
    assert_eq!(remaining[0].id, "ws:human-1");
}

#[tokio::test]
async fn paperclip_pc_file_opens_edits_and_exports_end_to_end() {
    let repo_root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .to_path_buf();
    let pc_path = repo_root.join("examples/paperclip/currents.pc");

    let store = SessionStore::new(
        LlmDesignerProvider::from_env(),
        AutoVisionProvider::from_env(),
        false,
    );
    let (sid, _, snap) = store
        .open_session(OpenSessionInput {
            source_path: Some(pc_path),
            ..Default::default()
        })
        .expect("open examples/paperclip/currents.pc directly in SessionStore");

    assert_eq!(snap["title"], "Currents (Paperclip)");
    assert_eq!(snap["designs"].as_array().unwrap().len(), 1);

    // Tune live params in the session (as Designer UI or MCP agent would)
    let (_, _) = store
        .dispatch_command(
            &sid,
            "params.set",
            &json!({ "values": { "lines": 188, "ink": "#ff00aa" } }),
            "designer",
            None,
        )
        .expect("params.set on .pc-backed session");

    // Export as Paperclip `.pc` via unified export pipeline (and verify via MCP too!)
    let pc_artifact = store
        .export_media(
            &sid,
            dotwork_server::ExportRequest {
                format: dotwork_server::ExportFormat::Paperclip,
                design_id: None,
                timeline: Default::default(),
                max_width: None,
                include_controls: true,
                glyph_threshold: None,
            },
        )
        .await
        .expect("export Paperclip .pc source");
    assert!(pc_artifact.filename.ends_with(".pc"));
    let pc_text = String::from_utf8(pc_artifact.bytes).expect("valid UTF-8 .pc");
    assert!(pc_text.contains("target dotwork/skin"), "{pc_text}");
    assert!(pc_text.contains("prop lines = 188"), "{pc_text}");
    assert!(pc_text.contains("prop ink = #ff00aa"), "{pc_text}");

    // Export as `.dotwork` bundle via MCP tool call
    let mcp_export = mcp::handle_rpc(
        store.clone(),
        json!({
            "jsonrpc": "2.0",
            "id": 202,
            "method": "tools/call",
            "params": {
                "name": "session_export",
                "arguments": { "sessionId": sid, "format": "pc" }
            }
        }),
    )
    .await;
    assert_eq!(mcp_export["result"]["isError"], false, "{mcp_export}");
}

#[tokio::test]
async fn multimedia_attachment_ingest_mcp_synthesis_and_dotproj_roundtrip() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let img1_path = tmp.path().join("sunrise.png");
    let img2_path = tmp.path().join("ocean.png");

    // Generate two distinct colorful synthetic PNG images on disk
    let mut img1 = image::RgbaImage::new(64, 48);
    for (x, y, px) in img1.enumerate_pixels_mut() {
        *px = image::Rgba([
            235,
            (90 + (y * 3).min(150)) as u8,
            (40 + (x * 2).min(120)) as u8,
            255,
        ]);
    }
    img1.save(&img1_path).expect("save sunrise.png");

    let mut img2 = image::RgbaImage::new(64, 48);
    for (x, y, px) in img2.enumerate_pixels_mut() {
        *px = image::Rgba([
            (20 + x).min(255) as u8,
            (110 + (y * 2).min(140)) as u8,
            225,
            255,
        ]);
    }
    img2.save(&img2_path).expect("save ocean.png");

    let store = SessionStore::new(
        LlmDesignerProvider::from_env(),
        AutoVisionProvider::from_env(),
        false,
    );

    // 1. Create project from 2 dropped images via MCP (no styleId yet -> asks/suggests styles!)
    let create_rpc = mcp::handle_rpc(
        store.clone(),
        json!({
            "jsonrpc": "2.0",
            "id": 301,
            "method": "tools/call",
            "params": {
                "name": "project_create_from_attachments",
                "arguments": {
                    "title": "Horizon Studies",
                    "paths": [img1_path.display().to_string(), img2_path.display().to_string()],
                    "clientName": "Claude"
                }
            }
        }),
    )
    .await;
    assert_eq!(create_rpc["result"]["isError"], false, "{create_rpc}");
    let content = create_rpc["result"]["content"].as_array().unwrap();
    // Should include text JSON + 2 derived thumbnail PNG image blocks for multimodal agent eyes
    assert!(content.len() >= 3, "expected text + 2 thumbnail images: {content:?}");
    assert_eq!(content[1]["type"], "image");
    assert_eq!(content[1]["mimeType"], "image/png");

    let created: Value = serde_json::from_str(content[0]["text"].as_str().unwrap()).unwrap();
    let sid = created["sessionId"].as_str().unwrap().to_string();
    assert_eq!(created["sources"].as_array().unwrap().len(), 2);
    let opts = created["styleSuggestions"]["options"].as_array().unwrap();
    assert!(
        opts.iter().any(|o| o["id"] == "brushwork-storyboard" && o["recommended"] == true),
        "expected brushwork-storyboard recommended for 2 images: {opts:?}"
    );

    // 2. Apply recommended brushwork-storyboard style via MCP
    let synth_rpc = mcp::handle_rpc(
        store.clone(),
        json!({
            "jsonrpc": "2.0",
            "id": 302,
            "method": "tools/call",
            "params": {
                "name": "project_apply_style",
                "arguments": {
                    "sessionId": sid,
                    "styleId": "brushwork-storyboard",
                    "clientName": "Claude"
                }
            }
        }),
    )
    .await;
    assert_eq!(synth_rpc["result"]["isError"], false, "{synth_rpc}");
    let synth_json: Value =
        serde_json::from_str(synth_rpc["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(synth_json["engine"], "particle");

    // Verify playable Brushwork assets/book.json has 2 scenes and 4 decomposed multi-layer paintings (env + subject per image)
    let book_bytes = store
        .get_asset(&sid, "book.json")
        .unwrap()
        .expect("book.json generated");
    let book_json: Value = serde_json::from_slice(&book_bytes).expect("valid book.json");
    assert_eq!(book_json["title"], "Horizon Studies");
    assert_eq!(book_json["scenes"].as_array().unwrap().len(), 2);
    let paintings_obj = book_json["paintings"].as_object().unwrap();
    assert_eq!(paintings_obj.len(), 4, "2 images x (env + subject): {paintings_obj:?}");
    assert!(paintings_obj.contains_key("src.sunrise.subject"));
    assert!(paintings_obj.contains_key("src.ocean.env"));

    // Verify `dotwork_target_schemas` MCP tool returns all 5 built-in schemas
    let schemas_rpc = mcp::handle_rpc(
        store.clone(),
        json!({
            "jsonrpc": "2.0",
            "id": 3025,
            "method": "tools/call",
            "params": { "name": "dotwork_target_schemas", "arguments": {} }
        }),
    )
    .await;
    assert_eq!(schemas_rpc["result"]["isError"], false, "{schemas_rpc}");
    let schemas_json: Value =
        serde_json::from_str(schemas_rpc["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(schemas_json["schemas"].as_array().unwrap().len(), 5);

    // Live .pc hot-reload: edit `pc/brushwork.pc` and confirm `hotReloaded: true` while preserving all 4 paintings!
    let existing_bw = store.read_pc_file(&sid, "brushwork.pc").unwrap().unwrap();
    let edited_bw = existing_bw.replace("duration: 7", "duration: 5.5");
    let hot_rpc = mcp::handle_rpc(
        store.clone(),
        json!({
            "jsonrpc": "2.0",
            "id": 3026,
            "method": "tools/call",
            "params": {
                "name": "project_write_pc",
                "arguments": {
                    "sessionId": sid,
                    "path": "brushwork.pc",
                    "content": edited_bw,
                    "clientName": "Claude"
                }
            }
        }),
    )
    .await;
    assert_eq!(hot_rpc["result"]["isError"], false, "{hot_rpc}");
    let hot_json: Value =
        serde_json::from_str(hot_rpc["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(hot_json["hotReloaded"], true, "{hot_json}");
    let reloaded_book: Value =
        serde_json::from_slice(&store.get_asset(&sid, "book.json").unwrap().unwrap()).unwrap();
    assert_eq!(reloaded_book["paintings"].as_object().unwrap().len(), 4);

    // 3. Also author a second target (`pc/card.pc` targeting html) importing `./theme.pc`
    let write_pc_rpc = mcp::handle_rpc(
        store.clone(),
        json!({
            "jsonrpc": "2.0",
            "id": 303,
            "method": "tools/call",
            "params": {
                "name": "project_write_pc",
                "arguments": {
                    "sessionId": sid,
                    "path": "card.pc",
                    "content": "target html\nimport \"./theme.pc\" as theme\npublic component HeroCard {\n  render div {\n    style extends theme.panelSurface {\n      padding: 20px\n    }\n    text \"Horizon Studies\"\n  }\n}\n",
                    "clientName": "Claude"
                }
            }
        }),
    )
    .await;
    assert_eq!(write_pc_rpc["result"]["isError"], false, "{write_pc_rpc}");

    // 4. Append a design decision note and read the conversation log
    let append_rpc = mcp::handle_rpc(
        store.clone(),
        json!({
            "jsonrpc": "2.0",
            "id": 304,
            "method": "tools/call",
            "params": {
                "name": "project_conversation_append",
                "arguments": {
                    "sessionId": sid,
                    "role": "user",
                    "author": "Craig",
                    "text": "Love the warm sunrise to cool ocean transition — keep both pc outputs!"
                }
            }
        }),
    )
    .await;
    assert_eq!(append_rpc["result"]["isError"], false, "{append_rpc}");

    let read_conv = mcp::handle_rpc(
        store.clone(),
        json!({
            "jsonrpc": "2.0",
            "id": 305,
            "method": "tools/call",
            "params": {
                "name": "project_conversation_read",
                "arguments": { "sessionId": sid }
            }
        }),
    )
    .await;
    let conv_json: Value =
        serde_json::from_str(read_conv["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
    let msgs = conv_json["messages"].as_array().unwrap();
    // Document commits (`project_write_pc`) belong in reconciler/transaction history rather than
    // synthetic chat spam, so the room thread holds attach + synth + user note (>= 3).
    assert!(msgs.len() >= 3, "expected attach + synth + user note: {msgs:?}");

    // 5. Export `.dotproj` ZIP and reopen into a brand-new SessionStore -> verify 100% persistence!
    let dotproj_bytes = store.export_dotproj(&sid, None).expect("export .dotproj");
    let store2 = SessionStore::new(
        LlmDesignerProvider::from_env(),
        AutoVisionProvider::from_env(),
        false,
    );
    let (sid2, _, snap2) = store2
        .open_session(OpenSessionInput {
            dotproj_bytes: Some(dotproj_bytes),
            ..Default::default()
        })
        .expect("reopen .dotproj");

    assert_eq!(snap2["title"], "Horizon Studies");
    assert_eq!(snap2["engine"], "particle");
    assert_eq!(snap2["sources"].as_array().unwrap().len(), 2);
    let (pc_entries, pc_files) = store2.list_pc_files(&sid2).unwrap();
    assert!(pc_files.contains_key("theme.pc"));
    assert!(pc_files.contains_key("brushwork.pc"));
    assert!(pc_files.contains_key("card.pc"));
    assert_eq!(pc_entries.len(), 3);
    let reopened_conv = store2.read_conversation(&sid2, "main").unwrap();
    assert_eq!(reopened_conv.len(), msgs.len());
    assert!(store2.get_asset(&sid2, "book.json").unwrap().is_some());
}

#[tokio::test]
async fn live_html_pc_compile_and_incremental_patch_stream() {
    let store = SessionStore::new(
        LlmDesignerProvider::from_env(),
        AutoVisionProvider::from_env(),
        false,
    );
    let (sid, _, _) = store
        .open_session(OpenSessionInput {
            source_path: Some(currents_dir()),
            ..Default::default()
        })
        .expect("open session");

    let card_v1 = r##"
target html
token accent = #ffffff
public component Badge {
  prop label = "Draft"
  render div root {
    style {
      padding: 12px
      color: var(accent)
    }
    text label
  }
}
"##;
    let first = store
        .write_pc_file(&sid, "badge.pc", card_v1, "designer")
        .expect("write badge.pc v1");
    assert!(first.hot_reloaded);
    assert!(first.html_output.is_some());
    assert!(first.html_patches.is_none());

    let compiled = store
        .compile_pc_engine(&sid, "badge.pc")
        .expect("compile_pc_engine");
    assert_eq!(compiled["targetId"], "html");
    assert_eq!(compiled["capabilities"]["supportsNodeRects"], true);
    assert_eq!(compiled["capabilities"]["supportsChildMounts"], true);

    let card_v2 = r##"
target html
token accent = #52ffd8
public component Badge {
  prop label = "Live"
  render div root {
    style {
      padding: 20px
      color: var(accent)
    }
    text label
  }
}
"##;
    let second = store
        .write_pc_file(&sid, "badge.pc", card_v2, "designer")
        .expect("write badge.pc v2");
    assert!(second.hot_reloaded);
    let patches = second.html_patches.expect("incremental htmlPatches");
    assert!(!patches.is_empty());
    let patches_json = serde_json::to_value(&patches).unwrap();
    let arr = patches_json.as_array().unwrap();
    assert!(arr.iter().any(|p| p["op"] == "setRootTokens"));
    assert!(arr.iter().any(|p| p["op"] == "replaceCssRule"));
    assert!(arr.iter().any(|p| p["op"] == "setText" && p["value"] == "Live"));
    assert!(!arr.iter().any(|p| p["op"] == "replaceNode"));
}

#[tokio::test]
async fn project_pc_index_classifies_files_and_fans_out_token_edits() {
    let store = SessionStore::new(
        LlmDesignerProvider::from_env(),
        AutoVisionProvider::from_env(),
        false,
    );
    let (sid, _, _) = store
        .open_session(OpenSessionInput {
            source_path: Some(currents_dir()),
            ..Default::default()
        })
        .expect("open session");

    // Create two canvases (`html` + `dotwork/skin`) sharing pure `theme.pc`
    let (html_path, html_out) = store
        .create_canvas_pc(&sid, "html", Some("hero"), "designer")
        .expect("create html canvas");
    assert_eq!(html_path, "hero.pc");
    assert!(
        html_out.diagnostics.is_empty(),
        "expected clean html canvas diagnostics, got: {:?}",
        html_out.diagnostics
    );

    let (skin_path, _) = store
        .create_canvas_pc(&sid, "dotwork/skin", Some("shader"), "designer")
        .expect("create skin canvas");
    assert_eq!(skin_path, "shader.pc");

    // Project Graph Index classifies tokenFiles, canvases, embeddableWidgets, allTokens
    let idx = store.project_pc_index(&sid).expect("project_pc_index");
    assert_eq!(idx["tokenFiles"].as_array().unwrap().len(), 1);
    assert_eq!(idx["tokenFiles"][0]["path"], "theme.pc");
    assert!(idx["allTokens"]["ink"].is_string());
    assert_eq!(idx["canvases"].as_array().unwrap().len(), 2);
    assert!(idx["embeddableWidgets"]
        .as_array()
        .unwrap()
        .iter()
        .any(|w| w["target"] == "dotwork/skin" && w["component"] == "Shader"));

    // Seed HTML cache, then edit pure `theme.pc` -> reactive fan-out patches `hero.pc`!
    let _ = store.compile_pc_engine(&sid, "hero.pc").unwrap();
    let updated_theme = store
        .read_pc_file(&sid, "theme.pc")
        .unwrap()
        .unwrap()
        .replace("#c9a3ea", "#00ffaa");
    let fanout = store
        .write_pc_file(&sid, "theme.pc", &updated_theme, "designer")
        .expect("update theme.pc");
    assert!(fanout.hot_reloaded);
    assert!(fanout.diagnostics.is_empty(), "{:?}", fanout.diagnostics);
    assert!(
        fanout.html_patches_by_canvas.contains_key("hero.pc"),
        "expected theme.pc edit to fan out patches to hero.pc"
    );
}

#[tokio::test]
async fn code_bundling_ai_validate_and_portable_behavior_dotwork_export() {
    let store = SessionStore::new(
        LlmDesignerProvider::from_env(),
        AutoVisionProvider::from_env(),
        false,
    );
    let (sid, _, _) = store
        .open_session(OpenSessionInput {
            source_path: Some(currents_dir()),
            ..Default::default()
        })
        .expect("open session");

    // Write a TypeScript behavior script under `code/`
    let write_res = store
        .write_code_file(
            &sid,
            "orb-snap.ts",
            r#"export function onTick(world: { setParam: (k: string, v: number) => void }, input: { time: number }) {
  world.setParam("energy", Math.sin(input.time));
}
"#,
        )
        .expect("write code/orb-snap.ts");
    assert_eq!(write_res["bundleOk"], true);

    // Reference it from a `.pc` canvas via `script("../code/orb-snap.ts", target: "behavior")`
    store
        .write_pc_file(
            &sid,
            "card.pc",
            r#"target html
public component InteractiveCard {
  script("../code/orb-snap.ts", target: "behavior")
  render div root {
    text "Interactive"
  }
}
"#,
            "ai",
        )
        .expect("write card.pc");

    // Single-call AI workspace validation checks `.pc` + `code/` + returns schemas
    let validation = store.validate_pc_workspace(&sid, true).expect("validate_pc_workspace");
    assert_eq!(validation["ok"], true, "validation failed: {validation}");
    assert!(validation["schemas"].as_array().unwrap().len() >= 3);

    // Exporting `.dotwork` automatically bundles portable ES2020 `behavior.js` into the ZIP archive
    let exported = store
        .export_dotwork(&sid, None, None)
        .expect("export .dotwork with behavior.js");
    let restored = dotwork_compiler::export::PackedBundle::from_bytes(
        &exported.bytes,
        None,
        dotwork_compiler::export::ReadLimits::default(),
    )
    .expect("read back exported .dotwork");
    let behavior_js = restored
        .behavior_js
        .expect("expected behavior.js embedded inside .dotwork ZIP");
    assert!(behavior_js.contains("__dotworkBehavior"));
    assert!(behavior_js.contains("onTick"));
}

#[tokio::test]
async fn streaming_pc_chunks_emit_incremental_html_patches_and_update_live_tree() {
    let store = SessionStore::new(
        LlmDesignerProvider::from_env(),
        AutoVisionProvider::from_env(),
        false,
    );
    let (sid, _, _) = store
        .open_session(OpenSessionInput {
            source_path: Some(currents_dir()),
            ..Default::default()
        })
        .expect("open session");

    // 1. Seed a shared tokens file and an HTML canvas importing it
    store
        .write_pc_file(&sid, "tokens.pc", "target any\npublic token accent = #6095ff\n", "ai")
        .expect("write tokens.pc");
    store
        .write_pc_file(
            &sid,
            "panel.pc",
            "target html\nimport \"./tokens.pc\" as theme\npublic component Panel {\n  render div root {\n    style { color: theme.accent }\n    text \"Initial\"\n  }\n}\n",
            "ai",
        )
        .expect("write panel.pc");

    // 2. Stream a partial/unclosed mid-token edit directly via stream_pc_chunk (no undo spam!)
    let partial = "target html\nimport \"./tokens.pc\" as theme\npublic component Panel {\n  render div root {\n    style { color: theme.accent }\n    text \"Streaming Live\"\n    div badge {\n      style { padding: 4px\n";
    let res = store
        .stream_pc_chunk(&sid, "panel.pc", "replace", partial, "mcp")
        .expect("stream partial chunk");
    assert_eq!(res["applied"], true);
    assert_eq!(res["recovered"], true);

    // Live pc-tree immediately reflects the streamed `badge` element!
    let tree = store
        .pc_layer_tree(&sid, Some("panel.pc"))
        .expect("live pc_layer_tree during stream");
    let tree_json = serde_json::to_string(&tree).unwrap();
    assert!(tree_json.contains("badge"), "expected streamed badge in pc-tree: {tree_json}");

    // 3. Commit flushes cleanly into workspace as one undoable checkpoint
    let final_src = "target html\nimport \"./tokens.pc\" as theme\npublic component Panel {\n  render div root {\n    style { color: theme.accent }\n    text \"Committed Live\"\n  }\n}\n";
    let commit = store
        .stream_pc_chunk(&sid, "panel.pc", "commit", final_src, "mcp")
        .expect("commit streamed pc");
    assert_eq!(commit["applied"], true);
    let persisted = store.read_pc_file(&sid, "panel.pc").unwrap().unwrap();
    assert!(persisted.contains("Committed Live"));
}

#[tokio::test]
async fn custom_project_engine_registers_schema_bundles_esm_and_compiles_pc() {
    let store = SessionStore::new(
        LlmDesignerProvider::from_env(),
        AutoVisionProvider::from_env(),
        false,
    );
    let (sid, _, _) = store
        .open_session(OpenSessionInput {
            source_path: Some(currents_dir()),
            ..Default::default()
        })
        .expect("open session");

    let schema_json = include_str!("../../../../examples/paperclip/engines/watercolor-sim/schema.json");
    let schema_res = store
        .write_engine_file(&sid, "watercolor-sim/schema.json", schema_json)
        .expect("write watercolor schema");
    assert_eq!(schema_res["bundleOk"], true);

    let engine_ts = r#"export const plugin = {
  targetId: "custom/watercolor",
  capabilities: { targetId: "custom/watercolor", label: "Watercolor", clockModel: "simulation" },
  createHost: () => ({ send() {}, subscribe: () => () => {}, dispose() {} }),
};
"#;
    let engine_res = store
        .write_engine_file(&sid, "watercolor-sim/engine.ts", engine_ts)
        .expect("write watercolor engine.ts");
    assert_eq!(engine_res["bundleOk"], true);

    store
        .write_pc_file(
            &sid,
            "lagoon.pc",
            r##"target custom/watercolor
public component Lagoon {
  render Paper sheet(tint: "#f5f0e6", wetness: 0.7) {
    Wash bloom(color: "#2a9d8f", x: 0.5, y: 0.5, radius: 0.25)
  }
}
"##,
            "ai",
        )
        .expect("write lagoon.pc");

    // Validation recognizes `custom/watercolor` via project `engines/watercolor-sim/schema.json`!
    let validation = store.validate_pc_workspace(&sid, false).expect("validate");
    assert_eq!(validation["ok"], true, "validation failed: {validation}");

    // Compile `lagoon.pc` through generic JSON lowering
    let compiled = store
        .compile_pc_engine(&sid, "lagoon.pc")
        .expect("compile custom watercolor pc");
    assert_eq!(compiled["targetId"], "custom/watercolor");

    // Bundle `engines/watercolor-sim/engine.ts` to live ESM
    let esm = store
        .bundle_engine_file(&sid, "watercolor-sim/engine.ts")
        .expect("bundle engine esm");
    assert!(esm.ok);
    assert!(esm.js.contains("custom/watercolor"));
}

#[test]
fn cutout_winged_subject_rigs_three_parts_and_valid_paperclip_bones() {
    use dotwork_server::ingest::image_to_brushwork_layers_with_cutout;
    use image::{ImageBuffer, ImageFormat, Rgba};
    use std::io::Cursor;

    // Synthesize a symmetric Blue Morpho butterfly on white paper + transparent CoreML cutout
    let (w, h) = (240u32, 160u32);
    let mut orig = ImageBuffer::from_pixel(w, h, Rgba([255u8, 255, 255, 255]));
    let mut cutout = ImageBuffer::from_pixel(w, h, Rgba([0u8, 0, 0, 0]));
    for y in 0..h {
        for x in 0..w {
            let nx = (x as f32 / w as f32) - 0.5;
            let ny = (y as f32 / h as f32) - 0.5;
            let in_body = nx.abs() < 0.04 && ny.abs() < 0.25;
            let lx = (nx + 0.22) / 0.22;
            let rx = (nx - 0.22) / 0.22;
            let wy = ny / 0.34;
            let in_left = lx * lx + wy * wy < 0.85;
            let in_right = rx * rx + wy * wy < 0.85;
            if in_body {
                let c = Rgba([40, 42, 46, 255]);
                orig.put_pixel(x, y, c);
                cutout.put_pixel(x, y, c);
            } else if in_left || in_right {
                let c = Rgba([58, 198, 232, 255]);
                orig.put_pixel(x, y, c);
                cutout.put_pixel(x, y, c);
            }
        }
    }
    let mut orig_bytes = Vec::new();
    image::DynamicImage::ImageRgba8(orig)
        .write_to(&mut Cursor::new(&mut orig_bytes), ImageFormat::Png)
        .unwrap();
    let mut cut_bytes = Vec::new();
    image::DynamicImage::ImageRgba8(cutout)
        .write_to(&mut Cursor::new(&mut cut_bytes), ImageFormat::Png)
        .unwrap();

    let decomp = image_to_brushwork_layers_with_cutout(
        &orig_bytes,
        Some(&cut_bytes),
        "morpho",
        4000,
    )
    .expect("decompose butterfly cutout");

    assert!(decomp.used_coreml_cutout);
    assert!(decomp.has_wing_rig, "symmetric butterfly should auto-rig wing bones");
    assert!(
        decomp.env_painting.is_none(),
        "clean white paper backdrop should omit noisy env dots"
    );
    assert_eq!(
        decomp.subject_painting["parts"],
        serde_json::json!(["body", "left_wing", "right_wing"])
    );
    let ps = decomp.subject_painting["p"].as_array().unwrap();
    assert!(ps.iter().any(|v| v == 0), "body dots present");
    assert!(ps.iter().any(|v| v == 1), "left_wing dots present");
    assert!(ps.iter().any(|v| v == 2), "right_wing dots present");
}

#[tokio::test]
#[ignore = "Manual macOS CoreML Vision runner invoked with DOTWORK_MAGIC_DROP_INPUT + DOTWORK_MAGIC_DROP_OUT_DIR"]
async fn run_real_coreml_magic_drop_from_env() {
    let input_path = PathBuf::from(
        std::env::var("DOTWORK_MAGIC_DROP_INPUT").expect("set DOTWORK_MAGIC_DROP_INPUT"),
    );
    let out_dir = PathBuf::from(
        std::env::var("DOTWORK_MAGIC_DROP_OUT_DIR").expect("set DOTWORK_MAGIC_DROP_OUT_DIR"),
    );
    std::fs::create_dir_all(&out_dir).expect("create out_dir");

    let store = SessionStore::new(
        LlmDesignerProvider::from_env(),
        AutoVisionProvider::from_env(),
        false,
    );
    let (sid, _, _) = store
        .open_session(OpenSessionInput {
            title: Some("Blue Morpho Butterfly".to_string()),
            engine: Some("particle".to_string()),
            ..Default::default()
        })
        .expect("open session");

    let filename = input_path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("butterfly.jpg")
        .to_string();
    let bytes = std::fs::read(&input_path).expect("read input image");

    store
        .ingest_attachments(
            &sid,
            vec![dotwork_server::ingest::AttachmentInput {
                filename: "blue-morpho.jpg".to_string(),
                bytes: Some(bytes),
                disk_path: None,
                media_type: Some("image/jpeg".to_string()),
                role: None,
                note: Some(format!("Original sketch: {filename}")),
            }],
            "designer",
        )
        .expect("ingest butterfly");

    let (synth, _snap) = store
        .synthesize_style_with_vision(&sid, "brushwork-painting", "designer")
        .await
        .expect("synthesize brushwork with CoreML Vision");

    println!("SYNTHESIS SUMMARY: {}", synth.summary);

    // Save CoreML cutout + mask derived artifacts
    let listing = store.list_sources(&sid).expect("list sources");
    for src in &listing.sources {
        for d in &src.derived {
            if let Some(b) = listing.files.get(&d.path) {
                let out_name = format!("{}.png", d.kind);
                std::fs::write(out_dir.join(&out_name), b).expect("write derived png");
                println!("WROTE derived/{out_name}: {} bytes ({:?}x{:?})", b.len(), d.width, d.height);
            }
        }
    }

    // Save Paperclip .pc files + validate via Paperclip compiler
    for (name, content) in &synth.pc_files {
        std::fs::write(out_dir.join(name), content).expect("write .pc file");
        println!("WROTE {name}: {} bytes", content.len());
    }
    let validation = store.validate_pc_workspace(&sid, false).expect("validate .pc");
    println!("PC VALIDATION: {}", serde_json::to_string_pretty(&validation).unwrap());
    assert_eq!(validation["ok"], true, "generated brushwork.pc must validate cleanly!");

    if let Some(book_bytes) = &synth.book_json {
        std::fs::write(out_dir.join("book.json"), book_bytes).expect("write book.json");
        println!("WROTE book.json: {} bytes", book_bytes.len());
    }

    let dotproj_bytes = store.export_dotproj(&sid, None).expect("export .dotproj");
    std::fs::write(out_dir.join("project.dotproj"), &dotproj_bytes)
        .expect("write project.dotproj");
    println!("WROTE project.dotproj: {} bytes", dotproj_bytes.len());
}

#[tokio::test]
async fn engine_synthesizer_streams_progress_and_builds_3d_skyline_entities() {
    use image::{ImageBuffer, ImageFormat, Rgba};
    use std::io::Cursor;

    // Synthesize a clean wide watercolor skyline test fixture (pastel sky + 5 vertical towers + foliage)
    let (w, h) = (360u32, 160u32);
    let mut img = ImageBuffer::from_pixel(w, h, Rgba([0, 0, 0, 0]));
    for y in 12..108 {
        for x in 10..350 {
            img.put_pixel(x, y, Rgba([212, 228, 244, 255])); // soft pastel sky wash
        }
    }
    let towers = [
        (36u32, 74u32, 62u32, Rgba([185, 118, 72, 255])),
        (82, 128, 26, Rgba([92, 126, 176, 255])),
        (138, 176, 32, Rgba([214, 182, 108, 255])),
        (188, 240, 44, Rgba([112, 152, 188, 255])),
        (252, 308, 28, Rgba([106, 132, 180, 255])),
    ];
    for (x0, x1, y0, col) in towers {
        for y in y0..138 {
            for x in x0..x1 {
                let is_edge = x == x0 || x == x1 - 1 || y == y0;
                img.put_pixel(x, y, if is_edge { Rgba([42, 46, 58, 255]) } else { col });
            }
        }
    }
    for y in 134..152 {
        for x in 20..340 {
            img.put_pixel(x, y, Rgba([98, 146, 118, 255])); // foreground foliage
        }
    }
    let mut png_bytes = Vec::new();
    image::DynamicImage::ImageRgba8(img)
        .write_to(&mut Cursor::new(&mut png_bytes), ImageFormat::Png)
        .unwrap();

    let store = SessionStore::new(
        LlmDesignerProvider::from_env(),
        AutoVisionProvider::from_env(),
        false,
    );
    let mut rx = store.subscribe();
    let (sid, _, _) = store
        .open_session(OpenSessionInput {
            title: Some("Skyline Test".to_string()),
            engine: Some("particle".to_string()),
            ..Default::default()
        })
        .unwrap();
    store
        .ingest_attachments(
            &sid,
            vec![dotwork_server::ingest::AttachmentInput {
                filename: "skyline.png".to_string(),
                bytes: Some(png_bytes),
                disk_path: None,
                media_type: Some("image/png".to_string()),
                role: None,
                note: None,
            }],
            "designer",
        )
        .unwrap();

    let (synth, _snap) = store
        .synthesize_style_with_options(&sid, "brushwork-painting", "designer", None)
        .await
        .expect("synthesize 3D skyline");

    // Collect real engine-emitted `synthesis_progress` events from the session event bus!
    let mut progress_events = Vec::new();
    while let Ok(ev) = rx.try_recv() {
        if ev.event_type == "synthesis_progress" {
            progress_events.push(ev);
        }
    }
    assert!(
        progress_events.len() >= 3,
        "expected engine-emitted synthesis_progress events, got {}",
        progress_events.len()
    );

    let book: Value = serde_json::from_slice(synth.book_json.as_ref().unwrap()).unwrap();
    let ents = book["entities"].as_object().unwrap();
    let building_keys: Vec<_> = ents.keys().filter(|k| k.starts_with("building_")).collect();
    assert!(
        building_keys.len() >= 4,
        "expected individual 3D building entities, got {building_keys:?}"
    );
    // Verify buildings actually carry 3D `z` coordinates!
    let first_paint = book["paintings"][format!("skyline.{}", building_keys[0])].as_object().unwrap();
    assert!(
        first_paint.contains_key("z"),
        "expected 3D z coordinates on extruded building painting"
    );
    // Verify generated Paperclip validates with zero errors!
    let validation = store.validate_pc_workspace(&sid, false).unwrap();
    assert_eq!(validation["ok"], true, "validation failed: {validation}");
}

#[tokio::test]
async fn chat_rerender_direction_change_and_full_undo_redo_history() {
    let mut img = image::RgbaImage::from_pixel(320, 160, image::Rgba([244, 240, 234, 255]));
    for (x0, x1, top, rgba) in [
        (30, 82, 42, [86u8, 128, 196, 255]),
        (94, 152, 22, [218u8, 178, 92, 255]),
        (164, 222, 34, [96u8, 158, 186, 255]),
        (234, 290, 50, [142u8, 114, 172, 255]),
    ] {
        for y in top..142 {
            for x in x0..x1 {
                img.put_pixel(x, y, image::Rgba(rgba));
            }
        }
    }
    let mut png_bytes = Vec::new();
    image::DynamicImage::ImageRgba8(img)
        .write_to(&mut std::io::Cursor::new(&mut png_bytes), image::ImageFormat::Png)
        .unwrap();

    let store = SessionStore::new(
        LlmDesignerProvider::from_env(),
        AutoVisionProvider::from_env(),
        false,
    );
    let (sid, _, _) = store
        .open_session(OpenSessionInput {
            title: Some("Skyline Iteration".to_string()),
            ..Default::default()
        })
        .unwrap();
    store
        .ingest_attachments(
            &sid,
            vec![dotwork_server::ingest::AttachmentInput {
                filename: "skyline.png".to_string(),
                bytes: Some(png_bytes),
                disk_path: None,
                media_type: Some("image/png".to_string()),
                role: None,
                note: None,
            }],
            "designer",
        )
        .unwrap();

    // 1. Initial synthesis -> Brushwork (history cursor = 1)
    let (_synth1, snap1) = store
        .synthesize_style_with_options(&sid, "brushwork-painting", "designer", None)
        .await
        .expect("initial brushwork");
    assert_eq!(snap1["engine"], "particle");
    assert_eq!(snap1["canUndo"], true);
    assert_eq!(snap1["canRedo"], false);
    assert_eq!(snap1["historyCursor"], 1);
    assert_eq!(snap1["sources"].as_array().unwrap().len(), 1);

    // 2. Chat re-render from immutable sources with new creative direction (nocturne + calm)
    let (turn_night, snap2) = store
        .designer_turn_with_options(
            &sid,
            "Re-render from scratch as a calm midnight nocturne skyline".to_string(),
            vec![],
            None,
            None,
        )
        .await
        .expect("chat rerender");
    assert!(turn_night.resynthesized);
    assert_eq!(snap2["engine"], "particle");
    assert_eq!(snap2["historyCursor"], 2);
    assert_eq!(snap2["sources"].as_array().unwrap().len(), 1);
    let book_night: Value =
        serde_json::from_slice(&store.get_asset(&sid, "book.json").unwrap().unwrap()).unwrap();
    assert_eq!(book_night["look"]["bg"], "#0b1020");

    // 3. Chat direction switch to an entirely different rendering engine (HTML / React Card)
    let (turn_html, snap3) = store
        .designer_turn_with_options(
            &sid,
            "Change direction — turn this into an HTML / React card in dark mode".to_string(),
            vec![],
            None,
            None,
        )
        .await
        .expect("chat switch to html");
    assert!(turn_html.resynthesized);
    assert_eq!(turn_html.style_id.as_deref(), Some("html-card"));
    assert_eq!(snap3["engine"], "html");
    assert_eq!(snap3["historyCursor"], 3);
    assert!(store.read_pc_file(&sid, "card.pc").unwrap().is_some());
    // Immutable sources remain intact after switching engines!
    assert_eq!(store.list_sources(&sid).unwrap().sources.len(), 1);

    // 4. Undo -> restores midnight nocturne Brushwork (`particle` + `#0b1020` book.json)!
    let (cp_undo1, snap_u1) = store.undo(&sid).expect("undo 1");
    assert!(cp_undo1.is_some());
    assert_eq!(snap_u1["engine"], "particle");
    assert_eq!(snap_u1["historyCursor"], 2);
    assert_eq!(snap_u1["canUndo"], true);
    assert_eq!(snap_u1["canRedo"], true);
    let book_after_undo1: Value =
        serde_json::from_slice(&store.get_asset(&sid, "book.json").unwrap().unwrap()).unwrap();
    assert_eq!(book_after_undo1["look"]["bg"], "#0b1020");

    // 5. Undo again -> restores original Painterly Brushwork (no midnight look.bg override)
    let (_cp_undo2, snap_u2) = store.undo(&sid).expect("undo 2");
    assert_eq!(snap_u2["historyCursor"], 1);
    let book_after_undo2: Value =
        serde_json::from_slice(&store.get_asset(&sid, "book.json").unwrap().unwrap()).unwrap();
    assert!(book_after_undo2.get("look").is_none());

    // 6. Redo twice -> jumps back to HTML / React Card!
    let _ = store.redo(&sid).expect("redo 1");
    let (_cp_redo2, snap_r2) = store.redo(&sid).expect("redo 2");
    assert_eq!(snap_r2["engine"], "html");
    assert_eq!(snap_r2["historyCursor"], 3);
    assert_eq!(snap_r2["canRedo"], false);

    // 7. Restore directly by checkpoint ID -> jumps back to midnight nocturne cleanly
    let hist = store.history(&sid).expect("history");
    let cp2_id = hist["entries"][2]["id"].as_str().unwrap().to_string();
    let (restored, snap_jump) = store
        .restore_history(&sid, Some(&cp2_id), None)
        .expect("restore by id");
    assert_eq!(restored.id, cp2_id);
    assert_eq!(snap_jump["engine"], "particle");
    assert_eq!(snap_jump["historyCursor"], 2);
    // Conversation log preserved both user prompts and AI replies!
    let conv = store.read_conversation(&sid, "main").unwrap();
    assert!(conv.iter().any(|m| m.role == "user" && m.text.contains("midnight nocturne")));
    assert!(conv.iter().any(|m| m.role == "user" && m.text.contains("HTML / React card")));
}

#[tokio::test]
async fn unified_workspace_doc_store_agent_js_and_pc_tx_reactors_and_undo_redo() {
    let store = SessionStore::new(
        LlmDesignerProvider::from_env(),
        AutoVisionProvider::from_env(),
        false,
    );
    let mut rx = store.subscribe();
    let (sid, _, _) = store
        .open_session(OpenSessionInput {
            title: Some("Unified Workspace Test".to_string()),
            ..Default::default()
        })
        .unwrap();

    // 1. Load an image into the same unified WorkspaceDocumentStore under `sources/`
    let mut img = image::RgbaImage::from_pixel(32, 32, image::Rgba([64, 140, 220, 255]));
    img.put_pixel(16, 16, image::Rgba([255, 220, 90, 255]));
    let mut png_bytes = Vec::new();
    image::DynamicImage::ImageRgba8(img)
        .write_to(&mut std::io::Cursor::new(&mut png_bytes), image::ImageFormat::Png)
        .unwrap();
    store
        .ingest_attachments(
            &sid,
            vec![dotwork_server::ingest::AttachmentInput {
                filename: "ref.png".to_string(),
                bytes: Some(png_bytes.clone()),
                disk_path: None,
                media_type: Some("image/png".to_string()),
                role: None,
                note: None,
            }],
            "designer",
        )
        .unwrap();

    // 2. Agent submits ONE atomic multi-file transaction via MCP (`dotwork_workspace_tx`)
    //    creating BOTH JavaScript (`code/behavior.ts`) AND Paperclip (`pc/card.pc`)!
    let mcp_tx1 = dotwork_server::mcp::handle_rpc(
        store.clone(),
        json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "tools/call",
            "params": {
                "name": "dotwork_workspace_tx",
                "arguments": {
                    "sessionId": sid,
                    "label": "Agent created card + spring JS",
                    "ops": [
                        {
                            "op": "put_text",
                            "path": "code/behavior.ts",
                            "content": "export const stiffness = 12;\nexport function tick(t: number) { return Math.sin(t * stiffness); }\n"
                        },
                        {
                            "op": "put_text",
                            "path": "pc/card.pc",
                            "content": "target html\npublic component HeroCard {\n  render div root {\n    style { padding: 16px }\n    text \"Hello v1\"\n  }\n}\n"
                        }
                    ]
                }
            }
        }),
    )
    .await;
    assert_eq!(mcp_tx1["result"]["isError"], false, "mcp tx1 failed: {mcp_tx1}");
    let tx1_text = mcp_tx1["result"]["content"][0]["text"].as_str().unwrap();
    let tx1_body: Value = serde_json::from_str(tx1_text).unwrap();
    assert_eq!(tx1_body["ok"], true);
    assert_eq!(tx1_body["bundleOk"], true);
    assert_eq!(tx1_body["hotReloaded"], true);

    // Seed HTML cache via compile so the next edit produces minimal HtmlPatches!
    let _ = store.compile_pc_engine(&sid, "card.pc").unwrap();

    // Verify all documents (image + JS + .pc) live in ONE unified WorkspaceDocumentStore
    let docs = store.list_workspace_docs(&sid).unwrap();
    assert!(docs.iter().any(|d| d.path.starts_with("sources/") && d.path.ends_with("ref.png")));
    assert!(docs.iter().any(|d| d.path == "code/behavior.ts"));
    assert!(docs.iter().any(|d| d.path == "pc/card.pc"));

    // Drain events from tx1 and verify BOTH CodeBundlerReactor AND HtmlReactor fired
    let mut saw_code = false;
    let mut saw_pc = false;
    while let Ok(ev) = rx.try_recv() {
        if ev.event_type == "code_updated" {
            saw_code = true;
        }
        if ev.event_type == "pc_updated" {
            saw_pc = true;
        }
    }
    assert!(saw_code, "expected CodeBundlerReactor to emit code_updated");
    assert!(saw_pc, "expected HtmlReactor to emit pc_updated");

    // 3. Agent range-patches JS (`stiffness = 12` -> `stiffness = 48`) AND updates card text in ONE tx
    let cur_js = store.read_code_file(&sid, "behavior.ts").unwrap().unwrap();
    let start = cur_js.find("12").unwrap();
    let mcp_tx2 = dotwork_server::mcp::handle_rpc(
        store.clone(),
        json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": "tools/call",
            "params": {
                "name": "dotwork_workspace_tx",
                "arguments": {
                    "sessionId": sid,
                    "label": "Agent tuned JS stiffness + card copy",
                    "ops": [
                        {
                            "op": "patch_text",
                            "path": "code/behavior.ts",
                            "startByte": start,
                            "endByte": start + 2,
                            "replacement": "48"
                        },
                        {
                            "op": "put_text",
                            "path": "pc/card.pc",
                            "content": "target html\npublic component HeroCard {\n  render div root {\n    style { padding: 16px }\n    text \"Hello v2\"\n  }\n}\n"
                        }
                    ]
                }
            }
        }),
    )
    .await;
    assert_eq!(mcp_tx2["result"]["isError"], false, "mcp tx2 failed: {mcp_tx2}");
    assert!(store
        .read_code_file(&sid, "behavior.ts")
        .unwrap()
        .unwrap()
        .contains("stiffness = 48"));
    assert!(store
        .read_pc_file(&sid, "card.pc")
        .unwrap()
        .unwrap()
        .contains("Hello v2"));

    // Clear queue before Undo so we verify Undo ALSO triggers reactors!
    while rx.try_recv().is_ok() {}

    // 4. Undo -> reverts BOTH JS (`48` -> `12`) AND `pc/card.pc` (`v2` -> `v1`) atomically,
    //    AND fires CodeBundlerReactor + HtmlReactor (with incremental HtmlPatches)!
    let (_cp, snap_u1) = store.undo(&sid).expect("undo tx2");
    assert_eq!(snap_u1["historyCursor"], 1);
    assert!(store
        .read_code_file(&sid, "behavior.ts")
        .unwrap()
        .unwrap()
        .contains("stiffness = 12"));
    assert!(store
        .read_pc_file(&sid, "card.pc")
        .unwrap()
        .unwrap()
        .contains("Hello v1"));

    let mut undo_saw_code = false;
    let mut undo_saw_html_patch = false;
    while let Ok(ev) = rx.try_recv() {
        if ev.event_type == "code_updated" {
            undo_saw_code = true;
        }
        if ev.event_type == "pc_updated"
            && ev.payload["htmlPatches"]
                .as_array()
                .is_some_and(|arr| !arr.is_empty())
        {
            undo_saw_html_patch = true;
        }
    }
    assert!(undo_saw_code, "expected Undo to trigger CodeBundlerReactor");
    assert!(undo_saw_html_patch, "expected Undo to emit incremental HtmlPatch diff");

    // 5. Undo again -> removes both `code/behavior.ts` & `pc/card.pc`, while immutable image source remains intact!
    let (_cp0, snap_u0) = store.undo(&sid).expect("undo tx1");
    assert_eq!(snap_u0["historyCursor"], 0);
    assert!(store.read_code_file(&sid, "behavior.ts").unwrap().is_none());
    assert!(store.read_pc_file(&sid, "card.pc").unwrap().is_none());
    assert_eq!(store.list_sources(&sid).unwrap().sources.len(), 1);

    // 6. Redo twice -> restores JS (`stiffness = 48`) and HTML (`Hello v2`) cleanly!
    store.redo(&sid).unwrap();
    store.redo(&sid).unwrap();
    assert!(store
        .read_code_file(&sid, "behavior.ts")
        .unwrap()
        .unwrap()
        .contains("stiffness = 48"));
    assert!(store
        .read_pc_file(&sid, "card.pc")
        .unwrap()
        .unwrap()
        .contains("Hello v2"));
}

#[tokio::test]
async fn grpc_remote_mobile_doodle_auth_and_synthesis_flow() {
    use dotwork_server::grpc::pb::dotwork_session_service_client::DotworkSessionServiceClient;
    use dotwork_server::grpc::pb::{
        AttachSourcesRequest, DesignerTurnRequest, GetAssetRequest, SourceAttachment,
        SynthesizeStyleRequest,
    };
    use dotwork_server::{
        AutoVisionProvider, DesignerProvider, DotprojArchive, GrpcServerConfig, GrpcSessionServer,
        LlmDesignerProvider, SessionStore,
    };
    use image::{DynamicImage, ImageFormat, Rgba, RgbaImage};
    use std::io::Cursor;
    use tonic::metadata::MetadataValue;
    use tonic::{Code, Request};

    // Draw a simple dark-ink doodle on white paper (simulating iPhone PencilKit export)
    let mut img = RgbaImage::from_pixel(160, 120, Rgba([255, 255, 255, 255]));
    for x in 40..120 {
        for y in 45..52 {
            img.put_pixel(x, y, Rgba([22, 24, 30, 255]));
        }
    }
    for y in 45..100 {
        for x in 76..84 {
            img.put_pixel(x, y, Rgba([22, 24, 30, 255]));
        }
    }
    let mut png_bytes = Vec::new();
    DynamicImage::ImageRgba8(img)
        .write_to(&mut Cursor::new(&mut png_bytes), ImageFormat::Png)
        .expect("encode doodle png");

    // Verify remote LLM provider never picks local CLI or Apple Foundation bridges
    let remote_llm = LlmDesignerProvider::from_env_remote();
    let caps = remote_llm.capabilities();
    assert_ne!(caps.provider, "claude-cli");
    assert_ne!(caps.provider, "codex-cli");
    assert_ne!(caps.provider, "apple-foundation");

    let store = SessionStore::new(remote_llm, AutoVisionProvider::from_env(), true);
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind grpc");
    let addr = listener.local_addr().expect("local addr");
    let incoming = TcpListenerStream::new(listener);

    let token = "mobile-secret-token-42";
    let grpc_svc =
        GrpcSessionServer::with_config(store.clone(), GrpcServerConfig::remote(Some(token.into())))
            .into_service();

    let server_task = tokio::spawn(async move {
        tonic::transport::Server::builder()
            .add_service(grpc_svc)
            .serve_with_incoming(incoming)
            .await
            .expect("grpc remote server");
    });

    let mut client = DotworkSessionServiceClient::connect(format!("http://{addr}"))
        .await
        .expect("connect grpc");

    fn authed<T>(msg: T, token: &str) -> Request<T> {
        let mut req = Request::new(msg);
        let val: MetadataValue<_> = format!("Bearer {token}").parse().unwrap();
        req.metadata_mut().insert("authorization", val);
        req
    }

    // 1. Missing or wrong bearer token must be rejected with Unauthenticated
    let unauth_err = client
        .list_sessions(Request::new(Empty {}))
        .await
        .unwrap_err();
    assert_eq!(unauth_err.code(), Code::Unauthenticated);

    let wrong_err = client
        .list_sessions(authed(Empty {}, "wrong-token"))
        .await
        .unwrap_err();
    assert_eq!(wrong_err.code(), Code::Unauthenticated);

    // 2. Host-local source_path is rejected in remote_mode
    let path_err = client
        .open_session(authed(
            OpenSessionRequest {
                title: "Bad".into(),
                source_path: "/etc/passwd".into(),
                ..Default::default()
            },
            token,
        ))
        .await
        .unwrap_err();
    assert_eq!(path_err.code(), Code::PermissionDenied);

    // 3. Open clean mobile session
    let opened = client
        .open_session(authed(
            OpenSessionRequest {
                title: "iPhone Doodle".into(),
                ..Default::default()
            },
            token,
        ))
        .await
        .expect("open session")
        .into_inner();
    assert!(opened.ok, "{}", opened.error);
    let sid = opened.session_id.clone();

    // 4. Subscribe to live session event stream
    let mut events = client
        .subscribe_events(authed(SessionIdRequest { session_id: sid.clone() }, token))
        .await
        .expect("subscribe events")
        .into_inner();

    // 5. Host-local source_path on AttachSources is also rejected in remote_mode
    let attach_path_err = client
        .attach_sources(authed(
            AttachSourcesRequest {
                session_id: sid.clone(),
                attachments: vec![SourceAttachment {
                    filename: "leak.png".into(),
                    source_path: "/tmp/secret.png".into(),
                    ..Default::default()
                }],
                replace: false,
                author: "mobile".into(),
            },
            token,
        ))
        .await
        .unwrap_err();
    assert_eq!(attach_path_err.code(), Code::PermissionDenied);

    // 6. Attach raw PNG sketch bytes over gRPC (zero base64)
    let attached = client
        .attach_sources(authed(
            AttachSourcesRequest {
                session_id: sid.clone(),
                attachments: vec![SourceAttachment {
                    filename: "doodle.png".into(),
                    media_type: "image/png".into(),
                    data: png_bytes,
                    source_path: String::new(),
                    note: String::new(),
                }],
                replace: true,
                author: "mobile".into(),
            },
            token,
        ))
        .await
        .expect("attach sources")
        .into_inner();
    assert!(attached.ok, "{}", attached.error);
    assert!(attached.sources_json.contains("doodle.png"));

    // 7. Synthesize Brushwork painting via gRPC
    let synth = client
        .synthesize_style(authed(
            SynthesizeStyleRequest {
                session_id: sid.clone(),
                style_id: "brushwork-painting".into(),
                art_direction: String::new(),
                author: "mobile".into(),
            },
            token,
        ))
        .await
        .expect("synthesize style")
        .into_inner();
    assert!(synth.ok, "{}", synth.error);
    assert_eq!(synth.engine, "particle");
    assert!(
        !synth.preview_png.is_empty(),
        "expected offline preview PNG bytes from synthesis"
    );
    assert!(
        !synth.quick_replies.is_empty(),
        "expected conversational quick_replies style chips for sketch"
    );

    // 8. Fetch compiled book.json + preview.png via GetAsset
    let book_asset = client
        .get_asset(authed(
            GetAssetRequest {
                session_id: sid.clone(),
                key: "book.json".into(),
            },
            token,
        ))
        .await
        .expect("get book.json")
        .into_inner();
    assert!(book_asset.ok, "{}", book_asset.error);
    assert_eq!(book_asset.media_type, "application/json");
    let book_val: Value = serde_json::from_slice(&book_asset.data).expect("valid book json");
    assert!(book_val["scenes"].is_array());

    // 9. Export portable .dotproj archive for Desktop handoff
    let exported = client
        .export_dotproj(authed(SessionIdRequest { session_id: sid.clone() }, token))
        .await
        .expect("export dotproj")
        .into_inner();
    assert!(exported.ok, "{}", exported.error);
    assert!(exported.filename.ends_with(".dotproj"));
    let archive = DotprojArchive::from_bytes(&exported.dotproj_bytes).expect("valid dotproj zip");
    assert_eq!(archive.manifest.title, "iPhone Doodle");

    // 10. Follow-up chat turn via gRPC returns quick_replies / resynthesized fields cleanly
    let turn = client
        .designer_turn(authed(
            DesignerTurnRequest {
                session_id: sid.clone(),
                prompt: "Reimagine as a warm watercolor dreamscape".into(),
                mode: "resynthesize".into(),
                style_id: "brushwork-painting".into(),
                ..Default::default()
            },
            token,
        ))
        .await
        .expect("designer turn")
        .into_inner();
    assert!(turn.ok, "{}", turn.error);
    assert!(turn.resynthesized);

    // 11. Verify live gRPC event stream received sources_updated & style_synthesized
    let mut saw_sources = false;
    let mut saw_synthesized = false;
    while let Ok(Ok(Some(ev))) =
        tokio::time::timeout(std::time::Duration::from_millis(200), events.message()).await
    {
        if ev.event_type == "sources_updated" {
            saw_sources = true;
        }
        if ev.event_type == "style_synthesized" {
            saw_synthesized = true;
        }
    }
    assert!(saw_sources, "expected sources_updated on gRPC event stream");
    assert!(
        saw_synthesized,
        "expected style_synthesized on gRPC event stream"
    );

    server_task.abort();
}

#[tokio::test]
async fn all_render_module_starters_compile_clean_paperclip() {
    let modules_root = PathBuf::from(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../libs/render-host/assets/modules"
    ));
    let store = SessionStore::new(
        LlmDesignerProvider::from_env(),
        AutoVisionProvider::from_env(),
        false,
    );

    let mut checked = 0usize;
    for entry in std::fs::read_dir(&modules_root).expect("read modules dir") {
        let dir = entry.expect("dir entry").path();
        if !dir.is_dir() {
            continue;
        }
        let skin_pc = dir.join("skin.pc");
        let theme_pc = dir.join("theme.pc");
        if dir.file_name().and_then(|s| s.to_str()) == Some("poster") {
            // `poster` is a JS plugin starter (non-shader), kept honest without a fake WGSL skin.pc
            continue;
        }
        assert!(
            skin_pc.exists() && theme_pc.exists(),
            "starter {:?} must include both theme.pc and skin.pc",
            dir
        );
        let (sid, _, _) = store
            .open_session(OpenSessionInput {
                source_path: Some(currents_dir()),
                ..Default::default()
            })
            .unwrap_or_else(|e| panic!("open host session for {:?} failed: {e}", dir));
        // Load theme.pc + skin.pc into the session workspace and compile via Paperclip
        let theme_src = std::fs::read_to_string(&theme_pc).expect("read theme.pc");
        let skin_src = std::fs::read_to_string(&skin_pc).expect("read skin.pc");
        let theme_out = store
            .write_pc_file(&sid, "theme.pc", &theme_src, "designer")
            .unwrap_or_else(|e| panic!("theme.pc failed for {:?}: {e}", dir));
        assert!(
            theme_out.diagnostics.is_empty(),
            "theme.pc diagnostics for {:?}: {:?}",
            dir,
            theme_out.diagnostics
        );
        let skin_out = store
            .write_pc_file(&sid, "skin.pc", &skin_src, "designer")
            .unwrap_or_else(|e| panic!("skin.pc failed for {:?}: {e}", dir));
        assert!(
            skin_out.diagnostics.is_empty(),
            "skin.pc diagnostics for {:?}: {:?}",
            dir,
            skin_out.diagnostics
        );
        checked += 1;
    }
    assert_eq!(checked, 7, "expected all 7 shader-backed render-host starter modules");
}

#[test]
fn brushwork_pc_single_source_of_truth_ast_mutations_and_undo_redo() {
    let store = SessionStore::new(LlmDesignerProvider::from_env(), AutoVisionProvider::from_env(), true);
    let (sid, _, _) = store
        .open_session(OpenSessionInput {
            title: Some("Brushwork SSOT Test".to_string()),
            engine: Some("particle".to_string()),
            ..Default::default()
        })
        .expect("open session");

    let initial_pc = r#"target dotwork/brushwork

public component Orb {
    render Entity {
        style {
            kind: "sphere"
            count: 600
            palette: [#e8c47a, #f5e2a8]
            turn: { axis: [0, 1, 0], angle: 0.4 }
        }
    }
}

public component Ribbon {
    render Thread {
        style {
            palette: [#e8c47a, #f6e09e]
            width: 0.012
            thickness: 2
        }
    }
}

public component Story {
    render Book {
        Scene opening {
            Orb orb_a(at: [0.25, 0.5], size: 0.14)
            Orb orb_b(at: [0.75, 0.5], size: 0.14)
            Ribbon ribbon(follows: [orb_a, orb_b])
        }

        Scene finale {
            Orb orb_a(at: [0.5, 0.5], size: 0.22)
        }
    }
}
"#;
    let written = store
        .write_pc_file(&sid, "brushwork.pc", initial_pc, "designer")
        .expect("write bodywork.pc");
    assert!(written.hot_reloaded, "BrushworkReactor should lower assets/book.json");

    let read_book = |label: &str| -> Value {
        let bytes = store
            .get_asset(&sid, "book.json")
            .expect(label)
            .expect("book.json exists");
        serde_json::from_slice(&bytes).expect("parse book.json")
    };

    let book_v1 = read_book("book.json v1");
    assert_eq!(book_v1["scenes"][0]["holds"]["orb_a"]["at"], json!([0.25, 0.5]));
    assert_eq!(book_v1["scenes"][1]["holds"]["orb_a"]["at"], json!([0.5, 0.5]));

    // 1. Live canvas drag via `brushwork.entity.transform` scoped to `opening`
    let (rev_after_drag, _) = store
        .dispatch_command(
            &sid,
            "brushwork.entity.transform",
            &json!({
                "scene": "opening",
                "holdId": "orb_a",
                "at": [0.33, 0.67],
                "size": 0.19
            }),
            "designer",
            None,
        )
        .expect("dispatch brushwork.entity.transform");
    assert!(rev_after_drag > 1);

    let pc_after_drag = store
        .read_pc_file(&sid, "brushwork.pc")
        .expect("read brushwork.pc")
        .expect("brushwork.pc exists");
    assert!(pc_after_drag.contains("0.33") && pc_after_drag.contains("0.67"));

    let book_v2 = read_book("book.json v2");
    assert_eq!(book_v2["scenes"][0]["holds"]["orb_a"]["at"], json!([0.33, 0.67]));
    assert_eq!(book_v2["scenes"][0]["holds"]["orb_a"]["size"], json!(0.19));
    // Scoped mutation must NOT touch `finale/orb_a`!
    assert_eq!(book_v2["scenes"][1]["holds"]["orb_a"]["at"], json!([0.5, 0.5]));

    // 2. Granular nested AST sub-key edit via `pc.mutate` (preserves sibling `turn.axis`!)
    store
        .dispatch_command(
            &sid,
            "pc.mutate",
            &json!({
                "path": "brushwork.pc",
                "label": "Adjust orb spin angle",
                "ops": [{
                    "op": "setElementStyleSubKey",
                    "element_id": "Orb/Entity",
                    "property": "turn",
                    "path": ["angle"],
                    "value": { "kind": "number", "value": 1.25 }
                }]
            }),
            "designer",
            None,
        )
        .expect("dispatch nested SetElementStyleSubKey");
    let pc_after_turn = store
        .read_pc_file(&sid, "brushwork.pc")
        .expect("read pc")
        .expect("pc exists");
    assert!(pc_after_turn.contains("1.25"), "updated turn.angle must be in brushwork.pc");
    assert!(pc_after_turn.contains("axis"), "sibling turn.axis must be preserved");
    let book_after_turn = read_book("book after turn");
    let orb_ent = &book_after_turn["entities"]["orb_a"];
    let turn_val = if orb_ent["turn"].is_object() {
        &orb_ent["turn"]
    } else {
        &orb_ent["forms"]["main"]["turn"]
    };
    assert_eq!(turn_val["angle"], json!(1.25), "book entities: {}", book_after_turn["entities"]);
    assert_eq!(turn_val["axis"], json!([0, 1, 0]));

    store
        .dispatch_command(
            &sid,
            "pc.mutate",
            &json!({
                "path": "brushwork.pc",
                "label": "Widen ribbon stroke",
                "ops": [{
                    "op": "setElementStyleDecl",
                    "element_id": "Ribbon/Thread",
                    "property": "width",
                    "value": { "kind": "number", "value": 0.024 }
                }]
            }),
            "designer",
            None,
        )
        .expect("dispatch pc.mutate");

    let ribbon_width = |book: &Value| -> Value {
        let ent = &book["entities"]["ribbon"];
        if ent["thread"]["width"].is_number() {
            ent["thread"]["width"].clone()
        } else {
            ent["forms"]["main"]["thread"]["width"].clone()
        }
    };

    let book_v3 = read_book("book.json v3");
    assert_eq!(ribbon_width(&book_v3), json!(0.024));

    // 3. Atomic Undo restores BOTH `pc/brushwork.pc` AND `assets/book.json`!
    let (undone_cp, _) = store.undo(&sid).expect("undo ribbon edit");
    assert!(undone_cp.is_some());
    let book_undo1 = read_book("book.json after undo 1");
    assert_eq!(ribbon_width(&book_undo1), json!(0.012));

    let _ = store.undo(&sid).expect("undo turn edit");
    let (undone_cp2, _) = store.undo(&sid).expect("undo drag edit");
    assert!(undone_cp2.is_some());
    let book_undo2 = read_book("book.json after undo 2");
    assert_eq!(book_undo2["scenes"][0]["holds"]["orb_a"]["at"], json!([0.25, 0.5]));

    // 4. Redo replays the drag cleanly!
    let (redone_cp, _) = store.redo(&sid).expect("redo drag edit");
    assert!(redone_cp.is_some());
    let book_redo = read_book("book.json after redo");
    assert_eq!(book_redo["scenes"][0]["holds"]["orb_a"]["at"], json!([0.33, 0.67]));
}

#[tokio::test]
async fn unified_multiplayer_human_peer_and_mcp_ai_reconciliation() {
    use dotwork_server::{Actor, ConflictPolicy, FieldPath, ReconcileStatus, StateOp};
    use paperclip::{Expr, MutationOp};

    let store = SessionStore::new(LlmDesignerProvider::from_env(), AutoVisionProvider::from_env(), true);
    let (sid, _, _) = store
        .open_session(OpenSessionInput {
            title: Some("Multiplayer Orbs".to_string()),
            engine: Some("particle".to_string()),
            ..Default::default()
        })
        .expect("open session");

    let initial_pc = r#"target dotwork/brushwork

public component Orb {
    render Entity {
        style {
            kind: "sphere"
            count: 500
            palette: [#e8c47a, #f5e2a8]
        }
    }
}

public component Ribbon {
    render Thread {
        style {
            palette: [#e8c47a, #f6e09e]
            width: 0.012
        }
    }
}

public component Story {
    render Book {
        Scene opening {
            Orb orb_a(at: [0.25, 0.5], size: 0.14)
            Orb orb_b(at: [0.75, 0.5], size: 0.14)
            Ribbon ribbon(follows: [orb_a, orb_b])
        }
    }
}
"#;
    store
        .write_pc_file(&sid, "brushwork.pc", initial_pc, "human:craig")
        .expect("seed brushwork.pc");
    let (base_rev, _) = store.snapshot(&sid).expect("snap base");

    let read_book = || -> Value {
        let bytes = store.get_asset(&sid, "book.json").unwrap().unwrap();
        serde_json::from_slice(&bytes).unwrap()
    };

    // 1. Craig moves `orb_a` based on `base_rev`
    let craig = Actor::from_origin("human:craig");
    let craig_move = store
        .reconcile_batch(
            &sid,
            craig.clone(),
            "Move orb_a",
            Some(base_rev),
            vec![StateOp::Pc {
                path: "brushwork.pc".into(),
                op: MutationOp::SetElementArg {
                    element_id: "opening/orb_a".into(),
                    arg: "at".into(),
                    path: vec![],
                    value: Expr::List(vec![Expr::Number(0.35), Expr::Number(0.65)]),
                },
            }],
            ConflictPolicy::RejectOnConflict,
        )
        .expect("craig move");
    assert!(matches!(
        craig_move.status,
        ReconcileStatus::Committed { merged_over_revs: 0, .. }
    ));

    // 2. MCP AI Agent widens `Ribbon/Thread` from the SAME STALE `base_rev` -> auto-merges cleanly!
    let mcp_ribbon = mcp::handle_rpc(
        store.clone(),
        json!({
            "jsonrpc": "2.0",
            "id": 101,
            "method": "tools/call",
            "params": {
                "name": "session_mutate",
                "arguments": {
                    "sessionId": sid,
                    "actorId": "agent:claude",
                    "label": "Widen ribbon",
                    "baseRev": base_rev,
                    "policy": "rejectOnConflict",
                    "ops": [{
                        "domain": "pc",
                        "path": "brushwork.pc",
                        "op": "setElementStyleDecl",
                        "element_id": "Ribbon/Thread",
                        "property": "width",
                        "value": { "kind": "number", "value": 0.028 }
                    }]
                }
            }
        }),
    )
    .await;
    assert_eq!(mcp_ribbon["result"]["isError"], false, "{mcp_ribbon}");
    let mcp_body: Value =
        serde_json::from_str(mcp_ribbon["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(mcp_body["result"]["status"], "committed");
    assert_eq!(mcp_body["result"]["merged_over_revs"], 1);
    let claude_ribbon_tx_id = mcp_body["result"]["tx"]["id"].as_str().unwrap().to_string();

    // 3. Remote peer Maya tries to move `opening/orb_a` from stale `base_rev` -> Blocked cleanly!
    let maya = Actor::from_origin("human:maya");
    let maya_conflict = store
        .reconcile_batch(
            &sid,
            maya.clone(),
            "Conflicting move",
            Some(base_rev),
            vec![StateOp::Pc {
                path: "brushwork.pc".into(),
                op: MutationOp::SetElementArg {
                    element_id: "opening/orb_a".into(),
                    arg: "at".into(),
                    path: vec![],
                    value: Expr::List(vec![Expr::Number(0.9), Expr::Number(0.1)]),
                },
            }],
            ConflictPolicy::RejectOnConflict,
        )
        .expect("maya conflict check");
    assert!(matches!(maya_conflict.status, ReconcileStatus::Blocked { .. }));

    // 4. Craig acquires a drag lease on `opening/orb_a/arg/at`
    let lease = store
        .acquire_lease(
            &sid,
            &craig,
            FieldPath::parse("pc/brushwork.pc/el/opening/orb_a/arg/at"),
            10_000,
        )
        .expect("acquire drag lease");

    // While leased: Claude's edit to `orb_a.at` is DEFERRED (doesn't fight Craig's cursor!)
    let claude = Actor::from_origin("agent:claude");
    let deferred = store
        .reconcile_batch(
            &sid,
            claude.clone(),
            "Nudge orb_a after drag",
            None,
            vec![StateOp::Pc {
                path: "brushwork.pc".into(),
                op: MutationOp::SetElementArg {
                    element_id: "opening/orb_a".into(),
                    arg: "at".into(),
                    path: vec![],
                    value: Expr::List(vec![Expr::Number(0.4), Expr::Number(0.6)]),
                },
            }],
            ConflictPolicy::DeferOnLease,
        )
        .expect("defer while leased");
    assert!(matches!(deferred.status, ReconcileStatus::Deferred { .. }));
    assert_eq!(read_book()["scenes"][0]["holds"]["orb_a"]["at"], json!([0.35, 0.65]));

    // Meanwhile Claude's edit to DISJOINT `orb_b.at` commits immediately!
    let orb_b_res = store
        .reconcile_batch(
            &sid,
            claude.clone(),
            "Move orb_b",
            None,
            vec![StateOp::Pc {
                path: "brushwork.pc".into(),
                op: MutationOp::SetElementArg {
                    element_id: "opening/orb_b".into(),
                    arg: "at".into(),
                    path: vec![],
                    value: Expr::List(vec![Expr::Number(0.82), Expr::Number(0.45)]),
                },
            }],
            ConflictPolicy::DeferOnLease,
        )
        .expect("disjoint orb_b");
    assert!(matches!(orb_b_res.status, ReconcileStatus::Committed { .. }));
    assert_eq!(read_book()["scenes"][0]["holds"]["orb_b"]["at"], json!([0.82, 0.45]));

    // Craig releases lease -> Claude's deferred `orb_a` edit auto-replays!
    let replayed = store.release_lease(&sid, &lease.id).expect("release lease");
    assert_eq!(replayed.len(), 1);
    assert!(matches!(replayed[0].status, ReconcileStatus::Committed { .. }));
    assert_eq!(read_book()["scenes"][0]["holds"]["orb_a"]["at"], json!([0.4, 0.6]));

    // 5. Per-Actor Undo: Craig undoes HIS edit -> restores orb_a to [0.25, 0.5] WITHOUT clobbering
    //    Claude's ribbon width (0.028) OR Claude's orb_b move ([0.82, 0.45])!
    let undone = store.undo_actor(&sid, craig.clone()).expect("craig undo");
    assert!(undone.is_some());
    let book_after_craig_undo = read_book();
    assert_eq!(book_after_craig_undo["scenes"][0]["holds"]["orb_a"]["at"], json!([0.25, 0.5]));
    assert_eq!(book_after_craig_undo["scenes"][0]["holds"]["orb_b"]["at"], json!([0.82, 0.45]));
    let ribbon_w = &book_after_craig_undo["entities"]["ribbon"]["thread"]["width"];
    let ribbon_w = if ribbon_w.is_number() {
        ribbon_w
    } else {
        &book_after_craig_undo["entities"]["ribbon"]["forms"]["main"]["thread"]["width"]
    };
    assert_eq!(ribbon_w, &json!(0.028));

    // 6. Selective Revert via MCP `session_revert_tx`: revert ONLY Claude's ribbon edit!
    let rev_mcp = mcp::handle_rpc(
        store.clone(),
        json!({
            "jsonrpc": "2.0",
            "id": 102,
            "method": "tools/call",
            "params": {
                "name": "session_revert_tx",
                "arguments": {
                    "sessionId": sid,
                    "txId": claude_ribbon_tx_id,
                    "actorId": "human:craig"
                }
            }
        }),
    )
    .await;
    assert_eq!(rev_mcp["result"]["isError"], false, "{rev_mcp}");
    let book_after_revert = read_book();
    let ribbon_w_after = &book_after_revert["entities"]["ribbon"]["thread"]["width"];
    let ribbon_w_after = if ribbon_w_after.is_number() {
        ribbon_w_after
    } else {
        &book_after_revert["entities"]["ribbon"]["forms"]["main"]["thread"]["width"]
    };
    assert_eq!(ribbon_w_after, &json!(0.012), "Claude's ribbon edit reverted cleanly");
    assert_eq!(book_after_revert["scenes"][0]["holds"]["orb_b"]["at"], json!([0.82, 0.45]), "orb_b untouched");
}

#[tokio::test]
async fn ai_interactivity_brief_simulate_input_and_paint_asset_roundtrip() {
    use dotwork_server::designer::{
        DesignerCapabilities, DesignerFuture, DesignerPatch, DesignerProvider, DesignerTurnInput,
        DesignerTurnOutput, GenerateImageFuture, VisionImageInput,
    };
    use dotwork_server::observe::{
        ParticipantKind, ParticipantPresence, PerfFocus, SimulatedInputStep, StudioFocus,
    };

    // Build a valid 16x16 colorful PNG in-memory for the mock image generator.
    let mut img = image::RgbaImage::new(16, 16);
    for y in 0..16 {
        for x in 0..16 {
            let inside = (x as i32 - 8).pow(2) + (y as i32 - 8).pow(2) <= 36;
            let px = if inside {
                image::Rgba([235, 164, 52, 255])
            } else {
                image::Rgba([248, 245, 238, 255])
            };
            img.put_pixel(x, y, px);
        }
    }
    let mut sample_png = Vec::new();
    {
        let mut cursor = std::io::Cursor::new(&mut sample_png);
        image::DynamicImage::ImageRgba8(img)
            .write_to(&mut cursor, image::ImageFormat::Png)
            .expect("encode mock png");
    }

    struct MockPainterProvider {
        png: Vec<u8>,
    }
    impl DesignerProvider for MockPainterProvider {
        fn capabilities(&self) -> DesignerCapabilities {
            DesignerCapabilities {
                ready: true,
                provider: "mock".to_string(),
                model: "mock-painter".to_string(),
                has_gemini: false,
                has_anthropic: false,
            }
        }
        fn turn<'a>(&'a self, _input: &'a DesignerTurnInput) -> DesignerFuture<'a> {
            Box::pin(async {
                Ok(DesignerTurnOutput {
                    provider: "mock".to_string(),
                    model: "mock-painter".to_string(),
                    reply: "ok".to_string(),
                    patch: DesignerPatch::default(),
                })
            })
        }
        fn generate_image<'a>(
            &'a self,
            _prompt: &'a str,
            _reference_images: &'a [VisionImageInput],
        ) -> GenerateImageFuture<'a> {
            let out = self.png.clone();
            Box::pin(async move { Ok(out) })
        }
    }

    let store = SessionStore::new(
        std::sync::Arc::new(MockPainterProvider {
            png: sample_png.clone(),
        }),
        AutoVisionProvider::from_env(),
        true,
    );
    let (sid, _, _) = store
        .open_session(OpenSessionInput {
            title: Some("AI Brief & Paint".to_string()),
            ..Default::default()
        })
        .expect("open session");

    let theme_pc = r#"
public token warmAmber #eba434
public token inkDark #1d2330
"#;
    store
        .write_pc_file(&sid, "theme.pc", theme_pc, "human:craig")
        .expect("write theme.pc");

    let brushwork_pc = r#"
target dotwork/brushwork
import "./theme.pc" as theme

public component Lantern {
  render Entity(label: "Lantern", dots: 500) {
    style {
      color: theme.warmAmber
    }
    Flow(kind: "breathe", speed: 1.0, far: 0.01)
  }
}

public component StoryBook {
  render Book(title: "Lantern Night") {
    Scene opening(name: "Opening") {
      Lantern lantern_a(at: [0.25, 0.5], size: 0.2)
    }
  }
}
"#;
    store
        .write_pc_file(&sid, "brushwork.pc", brushwork_pc, "human:craig")
        .expect("write brushwork.pc");

    // 1. Report live Studio telemetry (perf, rects, runtimeErrors, gesturePath) via presence.
    let mut rects = std::collections::BTreeMap::new();
    rects.insert(
        "lantern_a".to_string(),
        json!({ "x": 0.15, "y": 0.4, "w": 0.2, "h": 0.2 }),
    );
    let presence = ParticipantPresence {
        id: "ws:human-1".to_string(),
        connection_id: None,
        kind: ParticipantKind::Human,
        name: "Craig".to_string(),
        focus: Some(StudioFocus {
            selected_entity_id: Some("lantern_a".to_string()),
            perf: Some(PerfFocus {
                fps: 59.8,
                dot_count: 1240,
                entity_count: 2,
                scene_index: Some(0),
            }),
            rects,
            runtime_errors: vec!["behavior.js:3 warning".to_string()],
            gesture_path: vec![[0.2, 0.5], [0.4, 0.5]],
            ..Default::default()
        }),
        activity: None,
        updated_at_ms: dotwork_server::observe::now_epoch_ms(),
        ttl_ms: None,
    };
    store
        .update_presence(&sid, presence, Some(sample_png.clone()))
        .expect("update presence");

    // 2. Call MCP `session_brief` -> single-shot context with telemetry + AST outline + tokens + components.
    let brief_rpc = mcp::handle_rpc(
        store.clone(),
        json!({
            "jsonrpc": "2.0",
            "id": 201,
            "method": "tools/call",
            "params": {
                "name": "session_brief",
                "arguments": { "sessionId": sid, "includePreview": true }
            }
        }),
    )
    .await;
    assert_eq!(brief_rpc["result"]["isError"], false, "{brief_rpc}");
    let brief_content = brief_rpc["result"]["content"].as_array().unwrap();
    assert!(
        brief_content.iter().any(|c| c["type"] == "image"),
        "expected cached preview image in session_brief"
    );
    let brief_json: Value =
        serde_json::from_str(brief_content[0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(brief_json["focus"]["perf"]["fps"], json!(59.8));
    assert_eq!(brief_json["focus"]["perf"]["dotCount"], json!(1240));
    assert_eq!(
        brief_json["focus"]["rects"]["lantern_a"],
        json!({ "x": 0.15, "y": 0.4, "w": 0.2, "h": 0.2 })
    );
    assert_eq!(brief_json["focus"]["runtimeErrors"], json!(["behavior.js:3 warning"]));
    assert!(brief_json["pcOutline"].as_str().unwrap().contains("Lantern"));
    let comps = brief_json["components"].as_array().unwrap();
    let lantern = comps.iter().find(|c| c["name"] == "Lantern").expect("Lantern component");
    assert_eq!(lantern["rootTag"], json!("Entity"));
    assert!(lantern["rootSourceId"].as_str().is_some());

    // 3. Verify SimulatedInputStep JSON schema round-trip.
    let sim_steps: Vec<SimulatedInputStep> = serde_json::from_value(json!([
        { "action": "pointerMove", "x": 0.3, "y": 0.5 },
        { "action": "click", "x": 0.3, "y": 0.5 },
        { "action": "drag", "fromX": 0.3, "fromY": 0.5, "toX": 0.7, "toY": 0.5, "steps": 4 },
        { "action": "setDriver", "name": "scroll", "value": 0.6 },
        { "action": "fireCue", "id": "bloom" },
        { "action": "wait", "ms": 120 }
    ]))
    .expect("deserialize SimulatedInputStep");
    assert_eq!(sim_steps.len(), 6);

    // 4. Call MCP `session_paint_asset` -> generates PNG, samples dots, persists asset+painting,
    //    emits `public component GoldenFirefly`, inserts instance into `opening`, and supports atomic undo!
    let paint_rpc = mcp::handle_rpc(
        store.clone(),
        json!({
            "jsonrpc": "2.0",
            "id": 202,
            "method": "tools/call",
            "params": {
                "name": "session_paint_asset",
                "arguments": {
                    "sessionId": sid,
                    "name": "Golden Firefly",
                    "prompt": "A glowing firefly in warm watercolor strokes",
                    "matchCanvasStyle": true,
                    "cutout": false,
                    "maxDots": 600,
                    "insertIntoScene": "opening",
                    "at": [0.68, 0.32],
                    "size": 0.22
                }
            }
        }),
    )
    .await;
    assert_eq!(paint_rpc["result"]["isError"], false, "{paint_rpc}");
    let paint_content = paint_rpc["result"]["content"].as_array().unwrap();
    assert!(
        paint_content.iter().any(|c| c["type"] == "image"),
        "expected generated PNG preview in session_paint_asset"
    );
    let paint_json: Value =
        serde_json::from_str(paint_content[0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(paint_json["componentName"], json!("GoldenFirefly"));
    assert_eq!(paint_json["assetPath"], json!("assets/generated/golden_firefly.png"));
    assert_eq!(paint_json["paintingPath"], json!("assets/paintings/gen.golden_firefly.json"));
    assert!(paint_json["dotCount"].as_u64().unwrap() > 0);
    assert!(paint_json["insertedIntoScene"].as_str().is_some());

    // Confirm brushwork.pc now declares `public component GoldenFirefly` and places an instance in `opening`.
    let pc_after = store
        .read_pc_file(&sid, "brushwork.pc")
        .expect("read brushwork.pc after paint")
        .expect("brushwork.pc exists");
    assert!(pc_after.contains("public component GoldenFirefly"), "{pc_after}");
    assert!(pc_after.contains("GoldenFirefly golden_firefly"), "{pc_after}");

    // Atomic undo removes the painted component & instance cleanly.
    store.undo(&sid).expect("undo paint_asset");
    let pc_undone = store
        .read_pc_file(&sid, "brushwork.pc")
        .expect("read brushwork.pc after undo")
        .expect("brushwork.pc exists after undo");
    assert!(!pc_undone.contains("GoldenFirefly"), "undo should revert painted component");
}

#[tokio::test]
async fn structural_variations_and_multistep_chat_agent_loop_roundtrip() {
    use dotwork_server::designer::{
        DesignerCapabilities, DesignerFuture, DesignerPatch, DesignerProvider, DesignerTurnInput,
        DesignerTurnOutput, VisionImageInput, VisionJsonFuture,
    };
    use std::sync::atomic::{AtomicUsize, Ordering};

    struct ScriptedChatAgent {
        step: AtomicUsize,
    }
    impl DesignerProvider for ScriptedChatAgent {
        fn capabilities(&self) -> DesignerCapabilities {
            DesignerCapabilities {
                ready: true,
                provider: "mock".to_string(),
                model: "scripted-agent".to_string(),
                has_gemini: false,
                has_anthropic: false,
            }
        }
        fn turn<'a>(&'a self, _input: &'a DesignerTurnInput) -> DesignerFuture<'a> {
            Box::pin(async {
                Ok(DesignerTurnOutput {
                    provider: "mock".to_string(),
                    model: "scripted-agent".to_string(),
                    reply: "fallback".to_string(),
                    patch: DesignerPatch::default(),
                })
            })
        }
        fn vision_json<'a>(
            &'a self,
            _system_prompt: &'a str,
            _user_prompt: &'a str,
            _images: &'a [VisionImageInput],
        ) -> VisionJsonFuture<'a> {
            let n = self.step.fetch_add(1, Ordering::SeqCst);
            let payload = match n {
                0 => json!({
                    "thought": "Move lantern_a to the upper-right focal point",
                    "action": "pc_mutate",
                    "args": {
                        "path": "brushwork.pc",
                        "label": "Move lantern_a",
                        "ops": [{
                            "op": "setElementArg",
                            "element_id": "opening/lantern_a",
                            "arg": "at",
                            "path": [],
                            "value": { "kind": "list", "value": [{ "kind": "number", "value": 0.72 }, { "kind": "number", "value": 0.38 }] }
                        }]
                    }
                }),
                1 => json!({
                    "thought": "Add subtle pointer glow in behavior.js",
                    "action": "write_code",
                    "args": {
                        "path": "behavior.js",
                        "content": "export default { onPointerMove() { return { glow: 1 }; } };"
                    }
                }),
                _ => json!({
                    "done": true,
                    "reply": "Moved the lantern to [0.72, 0.38] and wired pointer glow in behavior.js.",
                    "quickReplies": [{ "label": "Make it warmer", "prompt": "Warm up the lantern color" }]
                }),
            };
            Box::pin(async move { Ok(payload) })
        }
    }

    let store = SessionStore::new(
        std::sync::Arc::new(ScriptedChatAgent {
            step: AtomicUsize::new(0),
        }),
        AutoVisionProvider::from_env(),
        true,
    );
    let (sid, _, _) = store
        .open_session(OpenSessionInput {
            title: Some("Agent & Structural Variations".to_string()),
            ..Default::default()
        })
        .expect("open session");

    let brushwork_pc = r#"
target dotwork/brushwork

public component Lantern {
  render Entity(label: "Lantern", dots: 400) {
    Flow(kind: "breathe", speed: 1.0, far: 0.01)
  }
}

public component StoryBook {
  render Book(title: "Agent Test") {
    Scene opening(name: "Opening") {
      Lantern lantern_a(at: [0.25, 0.5], size: 0.2)
    }
  }
}
"#;
    store
        .write_pc_file(&sid, "brushwork.pc", brushwork_pc, "human:craig")
        .expect("write brushwork.pc");

    // 1. Structural Staged Variation (`pcOps` + `codeWrites`) is non-destructive until applied,
    //    commits atomically on `variations.apply`, and reverts cleanly on `undo`.
    store
        .dispatch_command(
            &sid,
            "variations.propose",
            &json!({
                "variations": [{
                    "id": "branch-wide",
                    "label": "Wide Composition",
                    "rationale": "Bigger hero lantern + gentle breeze behavior",
                    "patch": {},
                    "pcOps": [{
                        "domain": "pc",
                        "path": "brushwork.pc",
                        "op": "setElementArg",
                        "element_id": "opening/lantern_a",
                        "arg": "size",
                        "value": { "kind": "number", "value": 0.42 }
                    }],
                    "codeWrites": {
                        "behavior.js": "export default { breeze: 0.6 };"
                    }
                }]
            }),
            "mcp",
            None,
        )
        .expect("propose structural variation");

    // Still untouched while staged!
    let pc_staged = store.read_pc_file(&sid, "brushwork.pc").unwrap().unwrap();
    assert!(pc_staged.contains("0.2"), "staged variation must not mutate before apply");
    assert!(
        store.read_code_file(&sid, "behavior.js").unwrap().is_none(),
        "behavior.js not written yet"
    );

    // Apply structural variation atomically.
    store
        .dispatch_command(
            &sid,
            "variations.apply",
            &json!({ "variationId": "branch-wide" }),
            "designer",
            None,
        )
        .expect("apply structural variation");

    let pc_applied = store.read_pc_file(&sid, "brushwork.pc").unwrap().unwrap();
    assert!(pc_applied.contains("0.42"), "pcOps applied: {pc_applied}");
    let js_applied = store
        .read_code_file(&sid, "behavior.js")
        .expect("read behavior.js")
        .expect("behavior.js written");
    assert!(js_applied.contains("breeze: 0.6"), "{js_applied}");

    // Single Undo reverts BOTH `.pc` and `behavior.js`!
    store.undo(&sid).expect("undo structural variation");
    let pc_after_undo = store.read_pc_file(&sid, "brushwork.pc").unwrap().unwrap();
    assert!(!pc_after_undo.contains("0.42"), "undo should restore original size");
    assert!(
        store.read_code_file(&sid, "behavior.js").unwrap().is_none(),
        "undo should remove behavior.js"
    );

    // 2. Built-in Studio Chat runs the multi-step tool-calling agent loop on `.pc` sessions!
    let (outcome, _snap) = store
        .designer_turn_with_options(
            &sid,
            "Move the lantern upper-right and add hover glow".to_string(),
            Vec::new(),
            None,
            None,
        )
        .await
        .expect("chat agent loop");

    assert_eq!(outcome.agent_steps.len(), 2, "expected 2 tool steps before done");
    assert_eq!(outcome.agent_steps[0]["action"], json!("pc_mutate"));
    assert_eq!(outcome.agent_steps[0]["ok"], json!(true));
    assert_eq!(outcome.agent_steps[1]["action"], json!("write_code"));
    assert_eq!(outcome.agent_steps[1]["ok"], json!(true));
    assert!(outcome.reply.contains("0.72"));
    assert_eq!(outcome.quick_replies.len(), 1);

    let pc_final = store.read_pc_file(&sid, "brushwork.pc").unwrap().unwrap();
    assert!(pc_final.contains("0.72") && pc_final.contains("0.38"), "{pc_final}");
    let js_final = store
        .read_code_file(&sid, "behavior.js")
        .expect("read behavior.js after chat")
        .expect("behavior.js created by chat agent");
    assert!(js_final.contains("onPointerMove"), "{js_final}");

    // Conversation log captured the touched `.pc` file!
    let conv = store.read_conversation(&sid, "main").expect("read conversation");
    let last_ai = conv.iter().rev().find(|m| m.role == "assistant").expect("assistant msg");
    assert!(last_ai.pc_files_touched.contains(&"brushwork.pc".to_string()));
}

#[tokio::test]
async fn universal_feedback_flywheel_enriches_persists_and_resolves_via_mcp() {
    use dotwork_server::observe::{ParticipantKind, ParticipantPresence, PerfFocus, StudioFocus};

    let store = SessionStore::new(
        LlmDesignerProvider::from_env(),
        AutoVisionProvider::from_env(),
        true,
    );
    let (sid, _, _) = store
        .open_session(OpenSessionInput {
            title: Some("Feedback Flywheel Test".to_string()),
            ..Default::default()
        })
        .expect("open session");

    let fake_png = vec![0x89u8, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A];
    store
        .update_presence(
            &sid,
            ParticipantPresence {
                id: "ws:human-1".to_string(),
                connection_id: None,
                kind: ParticipantKind::Human,
                name: "Craig".to_string(),
                focus: Some(StudioFocus {
                    selected_entity_id: Some("hero_lantern".to_string()),
                    perf: Some(PerfFocus {
                        fps: 60.0,
                        dot_count: 8200,
                        entity_count: 4,
                        scene_index: Some(0),
                    }),
                    runtime_errors: vec![],
                    ..Default::default()
                }),
                activity: None,
                updated_at_ms: dotwork_server::observe::now_epoch_ms(),
                ttl_ms: None,
            },
            Some(fake_png),
        )
        .expect("update presence");

    // 1. Submit feedback via MCP -> automatically captures project title, selected entity, perf, & screenshot path!
    let sub_rpc = mcp::handle_rpc(
        store.clone(),
        json!({
            "jsonrpc": "2.0",
            "id": 301,
            "method": "tools/call",
            "params": {
                "name": "feedback_submit",
                "arguments": {
                    "sessionId": sid,
                    "message": "Make the activity timeline cleaner",
                    "category": "ui-polish"
                }
            }
        }),
    )
    .await;
    assert_eq!(sub_rpc["result"]["isError"], false, "{sub_rpc}");
    let sub_json: Value =
        serde_json::from_str(sub_rpc["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
    let fb_id = sub_json["item"]["id"].as_str().unwrap().to_string();
    assert_eq!(sub_json["item"]["projectTitle"], json!("Feedback Flywheel Test"));
    assert_eq!(sub_json["item"]["selectedEntity"], json!("hero_lantern"));
    assert_eq!(sub_json["item"]["perf"]["fps"], json!(60.0));
    let shot_path = sub_json["item"]["screenshotPath"].as_str().expect("screenshot saved");
    assert!(std::path::Path::new(shot_path).is_file(), "screenshot exists on disk");

    // 2. List open feedback via MCP -> finds the item!
    let list_rpc = mcp::handle_rpc(
        store.clone(),
        json!({
            "jsonrpc": "2.0",
            "id": 302,
            "method": "tools/call",
            "params": {
                "name": "feedback_list",
                "arguments": { "status": "open" }
            }
        }),
    )
    .await;
    assert_eq!(list_rpc["result"]["isError"], false, "{list_rpc}");
    let list_json: Value =
        serde_json::from_str(list_rpc["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
    assert!(list_json["items"]
        .as_array()
        .unwrap()
        .iter()
        .any(|i| i["id"] == fb_id));

    // 3. Resolve feedback via MCP -> updates status & resolutionNote cleanly!
    let res_rpc = mcp::handle_rpc(
        store.clone(),
        json!({
            "jsonrpc": "2.0",
            "id": 303,
            "method": "tools/call",
            "params": {
                "name": "feedback_resolve",
                "arguments": {
                    "id": fb_id,
                    "status": "resolved",
                    "resolutionNote": "Redesigned activity rail cleanly."
                }
            }
        }),
    )
    .await;
    assert_eq!(res_rpc["result"]["isError"], false, "{res_rpc}");
    let res_json: Value =
        serde_json::from_str(res_rpc["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(res_json["item"]["status"], json!("resolved"));
    assert_eq!(
        res_json["item"]["resolutionNote"],
        json!("Redesigned activity rail cleanly.")
    );
}

#[tokio::test]
async fn live_view_streams_conversation_staging_and_feedback_with_cursor_resume() {
    use dotwork_server::live_views::{
        conversation_live_view, feedback_live_view, staging_live_view, ConversationQuery,
        FeedbackQuery, StagingQuery,
    };
    use dotwork_server::{ConversationMessage, SubmitFeedbackInput};
    use live_view::{Frame, LiveView};

    let store = SessionStore::new(
        LlmDesignerProvider::from_env(),
        AutoVisionProvider::from_env(),
        false,
    );
    let (sid, _, _) = store
        .open_session(OpenSessionInput {
            title: Some("LiveView Test".into()),
            engine: Some("particle".into()),
            ..Default::default()
        })
        .expect("open session");

    // 1. Conversation LiveView: Replace -> ordered_list Patch -> ?since=cursor Unchanged!
    store
        .append_conversation(
            &sid,
            "main",
            ConversationMessage {
                id: "m1".into(),
                role: "user".into(),
                author: "designer".into(),
                text: "Make the dusk warmer".into(),
                at_ms: 1000,
                rev: None,
                style_id: None,
                source_ids: vec![],
                pc_files_touched: vec![],
                quick_replies: vec![],
            },
        )
        .expect("append m1");

    let conv_view = conversation_live_view(store.clone());
    let mut stream = conv_view.watch(
        ConversationQuery {
            session_id: sid.clone(),
            thread: "main".into(),
        },
        None,
    );

    let first = stream.next().await.expect("first frame").expect("ok frame");
    let c1 = match first {
        Frame::Replace { cursor, value } => {
            assert_eq!(value.len(), 1);
            assert_eq!(value[0].id, "m1");
            cursor
        }
        other => panic!("expected Replace frame, got {other:?}"),
    };

    // Append second message -> should emit minimal ordered_list Patch frame!
    store
        .append_conversation(
            &sid,
            "main",
            ConversationMessage {
                id: "m2".into(),
                role: "assistant".into(),
                author: "designer-ai".into(),
                text: "Warmed the golden lantern rim.".into(),
                at_ms: 2000,
                rev: None,
                style_id: None,
                source_ids: vec![],
                pc_files_touched: vec![],
                quick_replies: vec![],
            },
        )
        .expect("append m2");

    let second = stream.next().await.expect("second frame").expect("ok frame");
    let c2 = match second {
        Frame::Patch { base, cursor, patch } => {
            assert_eq!(base, c1);
            assert_ne!(cursor, c1);
            assert_eq!(patch.len(), 1);
            assert_eq!(patch[0].index, 1);
            assert_eq!(patch[0].delete_count, 0);
            assert_eq!(patch[0].insert.len(), 1);
            assert_eq!(patch[0].insert[0].id, "m2");
            cursor
        }
        other => panic!("expected Patch frame, got {other:?}"),
    };

    // Reconnecting with `?since=c2` must emit Unchanged without re-sending the whole thread!
    let mut resumed = conv_view.watch(
        ConversationQuery {
            session_id: sid.clone(),
            thread: "main".into(),
        },
        Some(c2.clone()),
    );
    let resume_frame = resumed
        .next()
        .await
        .expect("resume frame")
        .expect("ok frame");
    assert_eq!(resume_frame, Frame::Unchanged { cursor: c2 });

    // 2. Staging LiveView: reflects proposed variations & updates over stream
    let stage_view = staging_live_view(store.clone());
    let snap = stage_view
        .read(StagingQuery {
            session_id: sid.clone(),
        })
        .await
        .expect("read staging");
    assert!(snap.value.proposals.is_empty());

    store
        .dispatch_command(
            &sid,
            "variations.propose",
            &json!({
                "variations": [
                    { "id": "v1", "label": "Amber Glow", "patch": { "setParams": { "warmth": 0.8 } } }
                ]
            }),
            "agent",
            None,
        )
        .expect("propose variation");
    let snap2 = stage_view
        .read(StagingQuery {
            session_id: sid.clone(),
        })
        .await
        .expect("read updated staging");
    assert_eq!(snap2.value.proposals.len(), 1);
    assert_eq!(snap2.value.proposals[0].label, "Amber Glow");
    assert_ne!(snap2.cursor, snap.cursor);

    // 3. Feedback LiveView: streams ordered_list Patch on new feedback submission
    let fb_view = feedback_live_view(store.clone());
    let mut fb_stream = fb_view.watch(
        FeedbackQuery {
            status: None,
            limit: 50,
        },
        None,
    );
    let fb_first = fb_stream
        .next()
        .await
        .expect("fb replace")
        .expect("ok fb frame");
    let fb_c1 = match fb_first {
        Frame::Replace { cursor, .. } => cursor,
        other => panic!("expected Replace for feedback, got {other:?}"),
    };

    let created_fb = store
        .submit_feedback(SubmitFeedbackInput {
            message: "LiveView feedback test".into(),
            category: Some("architecture".into()),
            source: Some("test".into()),
            session_id: Some(sid.clone()),
            ..Default::default()
        })
        .await
        .expect("submit feedback");

    let fb_second = fb_stream
        .next()
        .await
        .expect("fb patch")
        .expect("ok fb patch");
    match fb_second {
        Frame::Patch { base, patch, .. } => {
            assert_eq!(base, fb_c1);
            assert!(
                patch
                    .iter()
                    .any(|sp| sp.insert.iter().any(|item| item.id == created_fb.id)),
                "expected feedback item {} in splice patch",
                created_fb.id
            );
        }
        other => panic!("expected Patch for feedback, got {other:?}"),
    }

    // 4. HTTP content-negotiation over standalone_session_router (Accept: application/json vs text/event-stream)
    let app = dotwork_server::standalone_session_router(store.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let srv = tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });

    let client = reqwest::Client::new();
    let json_resp: Value = client
        .get(format!(
            "http://{addr}/api/dotwork/live/sessions/{sid}/conversation?thread=main"
        ))
        .header("Accept", "application/json")
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let http_cursor = json_resp["cursor"].as_str().expect("signed cursor").to_string();
    assert_eq!(json_resp["value"].as_array().unwrap().len(), 2);

    // Resume via SSE with ?since=<http_cursor> -> first SSE data line is Frame::Unchanged!
    let mut sse_resp = client
        .get(format!(
            "http://{addr}/api/dotwork/live/sessions/{sid}/conversation?thread=main&since={http_cursor}"
        ))
        .header("Accept", "text/event-stream")
        .send()
        .await
        .unwrap();
    assert_eq!(sse_resp.status(), reqwest::StatusCode::OK);
    let chunk = sse_resp.chunk().await.unwrap().expect("sse chunk");
    let text = String::from_utf8_lossy(&chunk);
    assert!(
        text.contains("\"type\":\"unchanged\"") && text.contains(&http_cursor),
        "expected unchanged SSE frame, got: {text}"
    );

    // 5. pc-tree LiveView streams live updates on ConvertToComponent & ConvertToSlot via pc.mutate
    let pc_source = r#"
target dotwork/brushwork

public component Main {
  render Book {
    Scene dusk(title: "Dusk") {
      Entity lantern
      Entity hill
    }
  }
}
"#;
    store
        .write_pc_file(&sid, "brushwork.pc", pc_source, "designer")
        .expect("write brushwork.pc");

    let tree_snap: Value = client
        .get(format!(
            "http://{addr}/api/dotwork/live/sessions/{sid}/pc-tree?entry=brushwork.pc"
        ))
        .header("Accept", "application/json")
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let tree_c1 = tree_snap["cursor"].as_str().expect("pc-tree cursor").to_string();
    assert_eq!(tree_snap["value"]["nodes"][0]["kind"], json!("component"));
    assert_eq!(tree_snap["value"]["nodes"][0]["children"][0]["kind"], json!("scene"));
    assert_eq!(tree_snap["value"]["nodes"][0]["children"][0]["sceneIndex"], json!(0));

    // Mutate: convert `lantern` into a reusable component via pc.mutate
    store
        .dispatch_command(
            &sid,
            "pc.mutate",
            &json!({
                "path": "brushwork.pc",
                "ops": [
                    { "op": "convertToComponent", "element_id": "lantern", "name": "Lantern" }
                ]
            }),
            "designer",
            None,
        )
        .expect("convertToComponent via pc.mutate");

    let tree_snap2: Value = client
        .get(format!(
            "http://{addr}/api/dotwork/live/sessions/{sid}/pc-tree?entry=brushwork.pc"
        ))
        .header("Accept", "application/json")
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_ne!(tree_snap2["cursor"].as_str().unwrap(), tree_c1);
    assert_eq!(tree_snap2["value"]["nodes"][0]["label"], json!("Lantern"));
    assert_eq!(tree_snap2["value"]["nodes"][0]["kind"], json!("component"));
    // Inside Main -> Dusk scene, `lantern` is now an Instance referencing Lantern!
    assert_eq!(
        tree_snap2["value"]["nodes"][1]["children"][0]["children"][0]["kind"],
        json!("instance")
    );
    assert_eq!(
        tree_snap2["value"]["nodes"][1]["children"][0]["children"][0]["componentRef"],
        json!("Lantern")
    );

    srv.abort();
}

#[tokio::test]
async fn opening_exploded_studio_ui_dotproj_exposes_active_pc_path_and_streams_live_html() {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let studio_ui_dir = manifest_dir
        .join("../../ui/src/studio-ui.dotproj")
        .canonicalize()
        .expect("studio-ui.dotproj exists");

    let store = SessionStore::new(
        LlmDesignerProvider::from_env(),
        AutoVisionProvider::from_env(),
        false,
    );
    let (sid, _, snap) = store
        .open_session(OpenSessionInput {
            source_path: Some(studio_ui_dir),
            ..Default::default()
        })
        .expect("open studio-ui.dotproj");

    // 1. Server is the single source of truth for `activePcPath`
    assert_eq!(snap["engine"], json!("html"));
    assert_eq!(snap["activePcPath"], json!("desktop-window.pc"));

    // 2. Initial compile succeeds cleanly and seeds `html_cache`
    let compiled = store
        .compile_pc_engine(&sid, "studio-showcase.pc")
        .expect("compile studio-showcase.pc");
    assert_eq!(compiled["targetId"], json!("html"));
    assert!(
        compiled["payload"]["components"]
            .as_array()
            .is_some_and(|c| !c.is_empty()),
        "compiled studio-showcase.pc must contain rendered HTML components"
    );

    // 3. Streaming partial chunk via `dotwork_pc_stream` updates both incremental patches AND mid-stream compile
    let mut rx = store.subscribe();
    let stream_res = store
        .stream_pc_chunk(
            &sid,
            "studio-showcase.pc",
            "replace",
            r#"target html
import "./tokens.pc" as theme
public component StudioShowcase {
  render div stage {
    span title {
      text "Streaming Live Proof"
"#,
            "mcp",
        )
        .expect("stream partial chunk");
    assert_eq!(stream_res["applied"], json!(true));
    assert_eq!(stream_res["recovered"], json!(true));

    let ev = tokio::time::timeout(std::time::Duration::from_secs(2), rx.recv())
        .await
        .expect("pc_updated event received")
        .expect("event ok");
    assert_eq!(ev.event_type, "pc_updated");
    assert!(
        ev.payload["htmlOutputsByCanvas"]
            .get("studio-showcase.pc")
            .is_none(),
        "warm seeded canvas pc_updated must be patch-only (omitting bloated full htmlOutputsByCanvas)"
    );
    assert!(
        ev.payload["htmlPatchesByCanvas"]["studio-showcase.pc"]
            .as_array()
            .is_some_and(|p| !p.is_empty()),
        "pc_updated must emit non-empty incremental HtmlPatches against seeded html_cache"
    );
    let wire_bytes = serde_json::to_string(&ev.payload).unwrap().len();
    assert!(
        wire_bytes < 32_768,
        "patch-only pc_updated payload should stay compact (<32KB), got {wire_bytes} bytes"
    );

    // Mid-stream compile reflects the live streaming overlay!
    let mid_compile = store
        .compile_pc_engine(&sid, "studio-showcase.pc")
        .expect("mid-stream compile");
    let mid_json = serde_json::to_string(&mid_compile["payload"]).unwrap();
    assert!(
        mid_json.contains("Streaming Live Proof"),
        "compile_pc_engine must overlay active streaming buffer"
    );

    // Abort cleanly restores committed studio-showcase.pc
    store
        .stream_pc_chunk(&sid, "studio-showcase.pc", "abort", "", "mcp")
        .expect("abort stream");
    let restored = store
        .compile_pc_engine(&sid, "studio-showcase.pc")
        .expect("restored compile");
    let restored_json = serde_json::to_string(&restored["payload"]).unwrap();
    assert!(
        restored_json.contains("LeftSidebarCanvas")
            && restored_json.contains("RightPanelCanvas")
            && restored_json.contains("StageChromeCanvas")
            && restored_json.contains("PrimitivesCanvas"),
        "abort must restore original 4-artboard studio-showcase.pc"
    );

    // Unified multiplayer selection knob: `session_select` sets agent focus.selectedLayerId,
    // `set_agent_activity` (e.g. `session_observe`) preserves it without wiping selection,
    // and `set_agent_selection(..., None, ...)` clears it cleanly.
    store.set_agent_selection(
        &sid,
        "mcp:agent-1",
        "Antigravity",
        Some("RightPanelCanvas".to_string()),
        Some("RightPanelCanvas".to_string()),
        dotwork_server::ParticipantActivity {
            status: dotwork_server::ActivityStatus::Proposing,
            label: Some("Designing Right Panel".to_string()),
            target_scope: Some("RightPanelCanvas".to_string()),
        },
        Some(30_000),
    );
    store.set_agent_activity(
        &sid,
        "mcp:agent-1",
        "Antigravity",
        dotwork_server::ParticipantActivity {
            status: dotwork_server::ActivityStatus::Observing,
            label: Some("Observing canvas".to_string()),
            target_scope: Some("RightPanelCanvas".to_string()),
        },
        Some(30_000),
    );
    let awareness_after_observe = store.awareness(&sid).expect("awareness");
    let agent = awareness_after_observe
        .iter()
        .find(|p| p.id == "mcp:agent-1")
        .expect("agent presence");
    assert_eq!(
        agent.focus.as_ref().and_then(|f| f.selected_layer_id.as_deref()),
        Some("RightPanelCanvas"),
        "set_agent_activity must preserve existing canvas selection focus"
    );
    store.set_agent_selection(
        &sid,
        "mcp:agent-1",
        "Antigravity",
        None,
        None,
        dotwork_server::ParticipantActivity {
            status: dotwork_server::ActivityStatus::Idle,
            label: None,
            target_scope: None,
        },
        Some(30_000),
    );
    let cleared = store
        .awareness(&sid)
        .expect("awareness")
        .into_iter()
        .find(|p| p.id == "mcp:agent-1")
        .expect("agent presence");
    assert!(
        cleared.focus.is_none(),
        "explicit None target must clear agent selection focus"
    );
}

#[tokio::test]
async fn unified_room_threads_fenced_claims_anchor_orphaning_policy_and_enriched_brief() {
    let store = SessionStore::new(
        LlmDesignerProvider::from_env(),
        AutoVisionProvider::from_env(),
        false,
    );
    let (sid, _, _) = store
        .open_session(OpenSessionInput {
            title: Some("Room Integration".to_string()),
            engine: Some("html".to_string()),
            ..Default::default()
        })
        .expect("open session");

    let tokens_pc = "public token surfaceBg \"#111114\"\npublic token inkPrimary \"#f4f4f6\"\n";
    let main_pc = r#"target html
import "./tokens.pc" as t

public component Card {
  prop title = "Demo"
  render div {
    style {
      background: t.surfaceBg
      color: t.inkPrimary
      padding: 12px
    }
    text title
    slot children
  }
}
"#;
    store.write_pc_file(&sid, "tokens.pc", tokens_pc, "mcp:antigravity").expect("tokens.pc");
    store.write_pc_file(&sid, "main.pc", main_pc, "mcp:antigravity").expect("main.pc");

    // 1. Create an anchored HTML comment thread + verify idempotency on message retry
    let create_res = mcp::handle_rpc(
        store.clone(),
        json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "tools/call",
            "params": {
                "name": "room_thread_create",
                "arguments": {
                    "sessionId": sid,
                    "threadId": "pin-card-1",
                    "anchor": {
                        "surface": "html",
                        "file": "main.pc",
                        "component": "Card",
                        "localUv": [0.5, 0.5],
                        "worldFallback": [100.0, 120.0]
                    },
                    "text": "Padding feels tight on Card",
                    "messageId": "op-msg-1"
                }
            }
        }),
    )
    .await;
    assert_eq!(create_res["result"]["isError"], false, "{create_res}");

    // Duplicate messageId retry must NOT create a second message
    let retry_res = mcp::handle_rpc(
        store.clone(),
        json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": "tools/call",
            "params": {
                "name": "room_message_post",
                "arguments": {
                    "sessionId": sid,
                    "threadId": "pin-card-1",
                    "text": "Duplicate retry text",
                    "messageId": "op-msg-1"
                }
            }
        }),
    )
    .await;
    assert_eq!(retry_res["result"]["isError"], false, "{retry_res}");
    assert_eq!(
        store.list_room_messages(&sid, Some("pin-card-1")).unwrap().len(),
        1,
        "idempotent messageId must deduplicate retries"
    );

    // 2. Enriched session_brief exposes tokensByCategory, component slots/file, openThreads, truncation flag
    let (brief, _) = store.brief_session(&sid, None, Some(4_000)).expect("brief");
    assert_eq!(brief["openThreadCount"], 1);
    assert_eq!(brief["pcOutlineTruncated"], false);
    assert!(brief["tokensByCategory"]["surface"].is_array());
    let card_comp = brief["components"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["name"] == "Card")
        .expect("Card in brief");
    assert_eq!(card_comp["file"], "main.pc");
    assert_eq!(card_comp["slots"], json!(["children"]));

    // 3. Fenced claim lease blocks stale token & competing actor, succeeds with real token
    let claim_ctx = dotwork_server::room::CallContext::mcp_agent(
        "antigravity",
        "Antigravity",
        "conn-a",
        dotwork_server::room::ToolPolicy::Owner,
    );
    let claim_reply = mcp::dispatch_session_tool(
        &store,
        &claim_ctx,
        "room_thread_claim",
        json!({ "sessionId": sid, "threadId": "pin-card-1", "ttlMs": 30_000 }),
    )
    .await
    .expect("claim");
    let lease_token = claim_reply.first_json()["lease"]["leaseToken"].as_u64().unwrap();

    let wrong_resolve = mcp::dispatch_session_tool(
        &store,
        &claim_ctx,
        "room_thread_resolve",
        json!({ "sessionId": sid, "threadId": "pin-card-1", "leaseToken": lease_token + 99 }),
    )
    .await;
    assert!(wrong_resolve.is_err(), "stale leaseToken must be rejected");

    let scoped_ctx = dotwork_server::room::CallContext::chat_agent(
        "turn-1",
        dotwork_server::room::ToolPolicy::ScopedAgent,
    );
    let blocked_code = mcp::dispatch_session_tool(
        &store,
        &scoped_ctx,
        "dotwork_write_code",
        json!({ "sessionId": sid, "path": "behavior.js", "content": "alert(1)" }),
    )
    .await;
    assert!(blocked_code.is_err(), "ScopedAgent must be denied dotwork_write_code");

    let ok_resolve = mcp::dispatch_session_tool(
        &store,
        &claim_ctx,
        "room_thread_resolve",
        json!({ "sessionId": sid, "threadId": "pin-card-1", "leaseToken": lease_token, "expectedVersion": 1 }),
    )
    .await
    .expect("resolve with matching leaseToken");
    assert_eq!(ok_resolve.first_json()["thread"]["status"], "resolved");

    // 4. Deleting Card in main.pc marks the HTML pin anchor explicitly orphaned
    let renamed_pc = "target html\npublic component Other {\n  render div { text \"Other\" }\n}\n";
    store.write_pc_file(&sid, "main.pc", renamed_pc, "mcp:antigravity").expect("rewrite main.pc");
    let threads = store.list_room_threads(&sid, None).unwrap();
    let pin = threads.iter().find(|t| t.id == "pin-card-1").unwrap();
    match pin.anchor.as_ref().unwrap() {
        dotwork_server::room::ThreadAnchor::Html { orphaned, .. } => {
            assert!(orphaned, "deleted component anchor must be marked orphaned");
        }
        other => panic!("unexpected anchor: {other:?}"),
    }
}

#[tokio::test]
async fn grpc_refactor_pc_and_dispatch_command_unity() {
    use dotwork_server::grpc::pb::dotwork_session_service_client::DotworkSessionServiceClient;
    use dotwork_server::grpc::pb::{CommandRequest, OpenSessionRequest, RefactorPcRequest};

    let store = SessionStore::new(
        LlmDesignerProvider::from_env(),
        AutoVisionProvider::from_env(),
        false,
    );
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind grpc");
    let addr = listener.local_addr().expect("local addr");
    let incoming = TcpListenerStream::new(listener);
    let grpc_svc = GrpcSessionServer::new(store.clone()).into_service();
    let server_task = tokio::spawn(async move {
        tonic::transport::Server::builder()
            .add_service(grpc_svc)
            .serve_with_incoming(incoming)
            .await
            .expect("grpc server");
    });

    let mut client = DotworkSessionServiceClient::connect(format!("http://{addr}"))
        .await
        .expect("connect grpc");

    let opened = client
        .open_session(OpenSessionRequest {
            title: "gRPC Refactor Unity".into(),
            ..Default::default()
        })
        .await
        .expect("open session")
        .into_inner();
    assert!(opened.ok, "{}", opened.error);
    let sid = opened.session_id;

    let tok_pc = "target html\npublic token accent = #2563eb\n";
    let ui_pc = "target html\nimport \"./tokens.pc\" as t\npublic component Btn {\n  render button {\n    style { color: t.accent }\n    text \"Go\"\n  }\n}\n";
    let page_pc = "target html\nimport \"./ui.pc\" as ui\npublic component Page {\n  render div { ui.Btn }\n}\n";
    store.write_pc_file(&sid, "tokens.pc", tok_pc, "designer").unwrap();
    store.write_pc_file(&sid, "ui.pc", ui_pc, "designer").unwrap();
    store.write_pc_file(&sid, "page.pc", page_pc, "designer").unwrap();

    let (rev_before, _) = store.snapshot(&sid).unwrap();

    // 1. Typed gRPC RefactorPc dry-run previews cross-file impact without mutating state
    let rename_btn_op = json!({
        "op": "renameComponent",
        "file": "ui.pc",
        "old_name": "Btn",
        "new_name": "PrimaryBtn",
    });
    let dry = client
        .refactor_pc(RefactorPcRequest {
            session_id: sid.clone(),
            op_json: rename_btn_op.to_string(),
            dry_run: true,
            origin: "designer".into(),
            expected_rev: 0,
            policy: String::new(),
            include_snapshot: false,
        })
        .await
        .expect("grpc dry-run refactor")
        .into_inner();
    assert!(dry.ok, "{}", dry.error);
    assert!(dry.dry_run);
    assert_eq!(dry.rev, rev_before, "dry-run must not bump rev");
    assert!(dry.changed_files.contains(&"ui.pc".to_string()));
    assert!(dry.changed_files.contains(&"page.pc".to_string()));
    assert!(store.read_pc_file(&sid, "page.pc").unwrap().unwrap().contains("ui.Btn"));

    // 2. Typed gRPC RefactorPc commit updates ui.pc + page.pc atomically
    let applied = client
        .refactor_pc(RefactorPcRequest {
            session_id: sid.clone(),
            op_json: rename_btn_op.to_string(),
            dry_run: false,
            origin: "designer".into(),
            expected_rev: 0,
            policy: String::new(),
            include_snapshot: true,
        })
        .await
        .expect("grpc commit refactor")
        .into_inner();
    assert!(applied.ok, "{}", applied.error);
    assert!(!applied.dry_run);
    assert!(applied.rev > rev_before);
    assert!(store.read_pc_file(&sid, "ui.pc").unwrap().unwrap().contains("component PrimaryBtn"));
    assert!(store.read_pc_file(&sid, "page.pc").unwrap().unwrap().contains("ui.PrimaryBtn"));

    // 3. Canonical DispatchCommand("pc.refactor") works identically over gRPC (and WS / HTTP /command)
    let cmd_reply = client
        .dispatch_command(CommandRequest {
            session_id: sid.clone(),
            command: "pc.refactor".into(),
            params_json: json!({
                "op": {
                    "op": "renameToken",
                    "file": "tokens.pc",
                    "old_name": "accent",
                    "new_name": "brand",
                }
            })
            .to_string(),
            origin: "designer".into(),
            expected_rev: 0,
        })
        .await
        .expect("grpc dispatch pc.refactor")
        .into_inner();
    assert!(cmd_reply.ok, "{}", cmd_reply.error);
    let snap: Value = serde_json::from_str(&cmd_reply.snapshot_json).unwrap();
    assert!(snap["refactorResult"]["changedFiles"]
        .as_array()
        .unwrap()
        .iter()
        .any(|v| v == "ui.pc"));
    assert!(store.read_pc_file(&sid, "tokens.pc").unwrap().unwrap().contains("token brand"));
    assert!(store.read_pc_file(&sid, "ui.pc").unwrap().unwrap().contains("t.brand"));

    // 4. Single per-actor undo via DispatchCommand rolls back both tokens.pc & ui.pc atomically
    let undo_reply = client
        .dispatch_command(CommandRequest {
            session_id: sid.clone(),
            command: "undo.actor".into(),
            params_json: "{}".into(),
            origin: "designer".into(),
            expected_rev: 0,
        })
        .await
        .expect("grpc undo.actor")
        .into_inner();
    assert!(undo_reply.ok, "{}", undo_reply.error);
    assert!(store.read_pc_file(&sid, "tokens.pc").unwrap().unwrap().contains("token accent"));
    assert!(store.read_pc_file(&sid, "ui.pc").unwrap().unwrap().contains("t.accent"));

    server_task.abort();
}

#[tokio::test]
async fn grpc_bidirectional_stream_pc_and_mcp_pc_refactor() {
    use dotwork_server::grpc::pb::dotwork_session_service_client::DotworkSessionServiceClient;
    use dotwork_server::grpc::pb::{OpenSessionRequest, StreamPcChunkRequest};
    use tokio_stream::wrappers::ReceiverStream;
    use tokio_stream::StreamExt as _;

    let store = SessionStore::new(
        LlmDesignerProvider::from_env(),
        AutoVisionProvider::from_env(),
        false,
    );
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind grpc");
    let addr = listener.local_addr().expect("local addr");
    let incoming = TcpListenerStream::new(listener);
    let grpc_svc = GrpcSessionServer::new(store.clone()).into_service();
    let server_task = tokio::spawn(async move {
        tonic::transport::Server::builder()
            .add_service(grpc_svc)
            .serve_with_incoming(incoming)
            .await
            .expect("grpc server");
    });

    let mut client = DotworkSessionServiceClient::connect(format!("http://{addr}"))
        .await
        .expect("connect grpc");

    let opened = client
        .open_session(OpenSessionRequest {
            title: "gRPC StreamPc + MCP Refactor".into(),
            ..Default::default()
        })
        .await
        .expect("open session")
        .into_inner();
    let sid = opened.session_id;

    let ui_v1 = "target html\npublic component Badge {\n  render span { text \"New\" }\n}\n";
    let page_pc = "target html\nimport \"./ui.pc\" as ui\npublic component Page {\n  render div { ui.Badge }\n}\n";
    store.write_pc_file(&sid, "ui.pc", ui_v1, "designer").unwrap();
    store.write_pc_file(&sid, "page.pc", page_pc, "designer").unwrap();

    // 1. Bidirectional gRPC StreamPc: stream partial AST chunks, then commit with rename suggestion
    let (tx, rx) = tokio::sync::mpsc::channel::<StreamPcChunkRequest>(8);
    let mut acks = client
        .stream_pc(ReceiverStream::new(rx))
        .await
        .expect("open StreamPc")
        .into_inner();

    tx.send(StreamPcChunkRequest {
        session_id: sid.clone(),
        path: "ui.pc".into(),
        mode: "replace".into(),
        chunk: "target html\npublic component Pill {\n  render span { text \"Live".into(),
        origin: "ide:vscode".into(),
        stream_id: "vscode-1".into(),
        base_rev: 0,
        include_snapshot: false,
    })
    .await
    .unwrap();
    let ack1 = acks.next().await.expect("ack1").expect("ok ack1");
    assert!(ack1.ok, "{}", ack1.error);
    assert_eq!(ack1.mode, "replace");
    assert!(ack1.applied, "partial unclosed .pc must recover live");

    tx.send(StreamPcChunkRequest {
        session_id: sid.clone(),
        path: "ui.pc".into(),
        mode: "append".into(),
        chunk: "\" }\n}\n".into(),
        origin: "ide:vscode".into(),
        stream_id: "vscode-1".into(),
        base_rev: 0,
        include_snapshot: false,
    })
    .await
    .unwrap();
    let ack2 = acks.next().await.expect("ack2").expect("ok ack2");
    assert!(ack2.ok, "{}", ack2.error);
    assert!(ack2.applied);

    tx.send(StreamPcChunkRequest {
        session_id: sid.clone(),
        path: "ui.pc".into(),
        mode: "commit".into(),
        chunk: String::new(),
        origin: "ide:vscode".into(),
        stream_id: "vscode-1".into(),
        base_rev: 0,
        include_snapshot: false,
    })
    .await
    .unwrap();
    let ack3 = acks.next().await.expect("ack3").expect("ok ack3");
    assert!(ack3.ok, "{}", ack3.error);
    assert_eq!(ack3.mode, "commit");
    assert!(ack3.applied);
    let suggestions: Value = serde_json::from_str(&ack3.refactor_suggestions_json).unwrap();
    assert!(
        suggestions
            .as_array()
            .unwrap()
            .iter()
            .any(|s| s["suggestedOp"]["op"] == "renameComponent"
                && s["suggestedOp"]["old_name"] == "Badge"
                && s["suggestedOp"]["new_name"] == "Pill"),
        "expected renameComponent suggestion on StreamPc commit, got {suggestions}"
    );
    drop(tx);

    // 2. MCP dotwork_pc_refactor executes a clean cross-file rename via the same engine
    store.write_pc_file(&sid, "ui.pc", ui_v1, "designer").unwrap();
    let mcp_ctx = dotwork_server::room::CallContext::mcp_agent(
        "antigravity",
        "Antigravity",
        "conn-refactor",
        dotwork_server::room::ToolPolicy::Owner,
    );
    let mcp_dry = mcp::dispatch_session_tool(
        &store,
        &mcp_ctx,
        "dotwork_pc_refactor",
        json!({
            "sessionId": sid,
            "dryRun": true,
            "op": {
                "op": "renameComponent",
                "file": "ui.pc",
                "old_name": "Badge",
                "new_name": "StatusPill",
            }
        }),
    )
    .await
    .expect("mcp dry-run refactor");
    assert_eq!(mcp_dry.first_json()["dryRun"], true);
    assert!(store.read_pc_file(&sid, "page.pc").unwrap().unwrap().contains("ui.Badge"));

    let mcp_apply = mcp::dispatch_session_tool(
        &store,
        &mcp_ctx,
        "dotwork_pc_refactor",
        json!({
            "sessionId": sid,
            "dryRun": false,
            "op": {
                "op": "renameComponent",
                "file": "ui.pc",
                "old_name": "Badge",
                "new_name": "StatusPill",
            }
        }),
    )
    .await
    .expect("mcp commit refactor");
    assert_eq!(mcp_apply.first_json()["ok"], true);
    assert!(store.read_pc_file(&sid, "ui.pc").unwrap().unwrap().contains("component StatusPill"));
    assert!(store.read_pc_file(&sid, "page.pc").unwrap().unwrap().contains("ui.StatusPill"));

    server_task.abort();
}

#[tokio::test]
async fn session_open_takes_a_chosen_id_and_reopens_it_unchanged() {
    let store = SessionStore::new(LlmDesignerProvider::from_env(), AutoVisionProvider::from_env(), true);
    let open = |id: u64, args: Value| {
        let store = store.clone();
        async move {
            mcp::handle_rpc(
                store,
                json!({"jsonrpc": "2.0", "id": id, "method": "tools/call", "params": {"name": "session_open", "arguments": args}}),
            )
            .await
        }
    };
    let first = open(1, json!({"sessionId": "agent-a", "path": currents_dir().display().to_string()})).await;
    assert_eq!(first["result"]["isError"], false, "{first}");
    let (rev, _) = store.snapshot("agent-a").expect("opened under the chosen id");

    // Reopening (even with no path) returns the same live session, untouched.
    let again = open(2, json!({"sessionId": "agent-a"})).await;
    assert_eq!(again["result"]["isError"], false, "{again}");
    assert_eq!(store.snapshot("agent-a").unwrap().0, rev);

    // A second agent gets its own session beside it.
    let other = open(3, json!({"sessionId": "agent-b"})).await;
    assert_eq!(other["result"]["isError"], false, "{other}");
    assert!(store.snapshot("agent-b").is_ok());

    let bad = open(4, json!({"sessionId": "../escape"})).await;
    assert_eq!(bad["result"]["isError"], true, "{bad}");
}
