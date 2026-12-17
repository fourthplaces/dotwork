use dotwork_server::mcp;
use dotwork_server::trajectory::{resolve_trajectory_log_path, TrajectoryRecord};
use dotwork_server::{
    AutoVisionProvider, LlmDesignerProvider, OpenSessionInput, SessionStore,
};
use serde_json::{json, Value};

fn make_store() -> std::sync::Arc<SessionStore> {
    SessionStore::new(
        LlmDesignerProvider::from_env(),
        AutoVisionProvider::disabled(),
        true,
    )
}

fn parse_tool_json(rpc_resp: &Value) -> Value {
    assert_eq!(rpc_resp["result"]["isError"], Value::Bool(false), "{rpc_resp}");
    let text = rpc_resp["result"]["content"][0]["text"]
        .as_str()
        .expect("tool text content");
    serde_json::from_str(text).expect("tool json payload")
}

#[tokio::test]
async fn mcp_exposes_paperclip_spec_resource_and_authoring_guide_prompt() {
    let store = make_store();

    // 1. resources/list advertises dotwork://paperclip/spec even with zero open sessions
    let list_res = mcp::handle_rpc(
        store.clone(),
        json!({ "jsonrpc": "2.0", "id": 1, "method": "resources/list", "params": {} }),
    )
    .await;
    let resources = list_res["result"]["resources"]
        .as_array()
        .expect("resources array");
    assert!(
        resources
            .iter()
            .any(|r| r["uri"] == "dotwork://paperclip/spec"),
        "missing dotwork://paperclip/spec resource: {resources:?}"
    );

    // 2. resources/read returns the compiler-generated language card + registered target schemas
    let read_res = mcp::handle_rpc(
        store.clone(),
        json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": "resources/read",
            "params": { "uri": "dotwork://paperclip/spec" }
        }),
    )
    .await;
    let content = &read_res["result"]["contents"][0];
    assert_eq!(content["uri"], "dotwork://paperclip/spec");
    assert_eq!(content["mimeType"], "text/markdown");
    let spec_text = content["text"].as_str().expect("spec text");
    assert!(spec_text.starts_with(&paperclip::render_language_card()));
    assert!(spec_text.contains("target html"));
    assert!(spec_text.contains("target dotwork/skin"));
    assert!(spec_text.contains("target dotwork/brushwork"));

    // 3. prompts/list + prompts/get for paperclip_authoring_guide
    let prompts_res = mcp::handle_rpc(
        store.clone(),
        json!({ "jsonrpc": "2.0", "id": 3, "method": "prompts/list", "params": {} }),
    )
    .await;
    let prompts = prompts_res["result"]["prompts"]
        .as_array()
        .expect("prompts array");
    assert!(
        prompts
            .iter()
            .any(|p| p["name"] == "paperclip_authoring_guide"),
        "missing paperclip_authoring_guide prompt: {prompts:?}"
    );

    let prompt_get = mcp::handle_rpc(
        store.clone(),
        json!({
            "jsonrpc": "2.0",
            "id": 4,
            "method": "prompts/get",
            "params": {
                "name": "paperclip_authoring_guide",
                "arguments": { "sessionId": "sess-42", "target": "html" }
            }
        }),
    )
    .await;
    let prompt_text = prompt_get["result"]["messages"][0]["content"]["text"]
        .as_str()
        .expect("prompt text");
    assert!(prompt_text.contains("paperclip_verify"));
    assert!(prompt_text.contains("sess-42"));
    assert!(prompt_text.contains("target html"));
    assert!(prompt_text.contains("# Paperclip v2 (`.pc`) Language Card"));

    // 4. Default coding profile tools/list advertises the exact 13 flat tools including dotwork_verify
    let tools_res = mcp::handle_rpc(
        store,
        json!({ "jsonrpc": "2.0", "id": 5, "method": "tools/list", "params": {} }),
    )
    .await;
    let tools = tools_res["result"]["tools"].as_array().expect("tools array");
    assert_eq!(tools.len(), 13, "default coding profile must advertise exactly 13 flat tools");
    assert!(
        tools.iter().any(|t| t["name"] == "dotwork_verify"),
        "missing dotwork_verify tool"
    );
}

#[tokio::test]
async fn paperclip_verify_returns_suggestive_diagnostics_on_errors_without_staging() {
    let store = make_store();
    let (sid, _, _) = store
        .open_session(OpenSessionInput {
            title: Some("AI DX Verify".to_string()),
            ..Default::default()
        })
        .expect("open session");

    store
        .write_pc_file(
            &sid,
            "tokens.pc",
            "public token accent = #52ffd8\npublic token ink = #f4f6fb\n",
            "tester",
        )
        .expect("write tokens.pc");

    // 1. Parse error path
    let syntax_resp = mcp::handle_rpc(
        store.clone(),
        json!({
            "jsonrpc": "2.0",
            "id": 10,
            "method": "tools/call",
            "params": {
                "name": "paperclip_verify",
                "arguments": {
                    "sessionId": sid,
                    "path": "card.pc",
                    "source": "target html\npublic component Broken { render div {\n",
                    "stage": true
                }
            }
        }),
    )
    .await;
    let syntax_json = parse_tool_json(&syntax_resp);
    assert_eq!(syntax_json["ok"], false);
    assert_eq!(syntax_json["valid"], false);
    assert_eq!(syntax_json["stage"], "parse");
    assert_eq!(syntax_json["staged"], false);
    assert_eq!(syntax_json["diagnostics"][0]["code"], "pc.syntax_error");

    // 2. Semantic error path with suggestive "Did you mean?" diagnostics against session's tokens.pc
    let bad_pc = r#"
target html
import "./tokens.pc" as t

public style baseCard {
  color: t.ink
}

public component Pill {
  render span root {
    span label { text "Hi" }
  }
}

public component Card {
  render div root {
    style extends baseCrd {
      background: var(t.accnt)
    }
    Pill {
      override labl {
        style { color: t.ink }
      }
    }
  }
}
"#;
    let bad_resp = mcp::handle_rpc(
        store.clone(),
        json!({
            "jsonrpc": "2.0",
            "id": 11,
            "method": "tools/call",
            "params": {
                "name": "paperclip_verify",
                "arguments": {
                    "sessionId": sid,
                    "path": "card.pc",
                    "source": bad_pc,
                    "stage": true
                }
            }
        }),
    )
    .await;
    let bad_json = parse_tool_json(&bad_resp);
    assert_eq!(bad_json["ok"], false);
    assert_eq!(bad_json["valid"], false);
    assert_eq!(bad_json["stage"], "validate");
    assert_eq!(bad_json["staged"], false);

    let diags = bad_json["diagnostics"].as_array().expect("diagnostics array");
    assert!(
        diags.iter().any(|d| {
            d["code"] == "pc.unknown_token"
                && d["message"]
                    .as_str()
                    .is_some_and(|m| m.contains("Did you mean `var(t.accent)`?"))
        }),
        "expected token suggestion in diagnostics: {diags:?}"
    );
    assert!(
        diags.iter().any(|d| {
            d["code"] == "pc.unknown_style_mixin"
                && d["message"]
                    .as_str()
                    .is_some_and(|m| m.contains("Did you mean `baseCard`?"))
        }),
        "expected mixin suggestion in diagnostics: {diags:?}"
    );
    assert!(
        diags.iter().any(|d| {
            d["code"] == "pc.unknown_override_target"
                && d["message"]
                    .as_str()
                    .is_some_and(|m| m.contains("Did you mean `label`?"))
        }),
        "expected override target suggestion in diagnostics: {diags:?}"
    );

    // Confirm nothing was staged on error
    let obs = store.observe(&sid).expect("observe");
    assert!(obs.staging.is_empty(), "invalid .pc must never be staged");
}

#[tokio::test]
async fn paperclip_verify_happy_path_stages_applies_and_logs_opt_in_trajectory() {
    let store = make_store();
    let (sid, _, _) = store
        .open_session(OpenSessionInput {
            title: Some("AI DX Happy".to_string()),
            ..Default::default()
        })
        .expect("open session");

    store
        .write_pc_file(
            &sid,
            "tokens.pc",
            "public token accent = #52ffd8\npublic token ink = #f4f6fb\npublic token surface = #141820\n",
            "tester",
        )
        .expect("write tokens.pc");

    let initial_pc = r#"target html
import "./tokens.pc" as t

public component Card {
  render article root {
    style { background: t.surface; color: t.ink }
    h2 heading { text "Before" }
  }
}
"#;
    store
        .write_pc_file(&sid, "card.pc", initial_pc, "tester")
        .expect("write initial card.pc");

    let updated_pc = r#"target html
import "./tokens.pc" as t

public component Card {
  variant hovered trigger { ":hover" }
  render article root {
    style { background: t.surface; color: t.ink; padding: 16px }
    style variant hovered { borderColor: t.accent }
    h2 heading { text "After" }
  }
}
"#;

    let tmp = tempfile::tempdir().expect("tempdir");
    let traj_path = tmp.path().join("trajectories.jsonl");

    // 1. Default opt-in check: without env vars or explicit path, trajectory logger stays inactive
    if std::env::var("DOTWORK_LOG_TRAJECTORIES").is_err()
        && std::env::var("DOTWORK_TRAJECTORY_FILE").is_err()
    {
        assert!(resolve_trajectory_log_path(None).is_none());
    }

    // 2. Verify + stage non-destructively + log to explicit trajectoryPath
    let ok_resp = mcp::handle_rpc(
        store.clone(),
        json!({
            "jsonrpc": "2.0",
            "id": 20,
            "method": "tools/call",
            "params": {
                "name": "paperclip_verify",
                "arguments": {
                    "sessionId": sid,
                    "path": "card.pc",
                    "source": updated_pc,
                    "variants": ["hovered"],
                    "stage": true,
                    "label": "Accent Hover Border",
                    "rationale": "Adds subtle accent border on hover.",
                    "request": "Add an accent hover border to Card",
                    "trajectoryPath": traj_path.to_string_lossy()
                }
            }
        }),
    )
    .await;
    let ok_json = parse_tool_json(&ok_resp);
    assert_eq!(ok_json["ok"], true, "{ok_json}");
    assert_eq!(ok_json["valid"], true, "{ok_json}");
    assert_eq!(ok_json["errorCount"], 0);
    assert_eq!(ok_json["target"], "html");
    assert_eq!(ok_json["lowerSummary"]["target"], "html");
    assert_eq!(ok_json["lowerSummary"]["componentCount"], 1);
    assert_eq!(ok_json["variantEvaluations"][0]["variant"], "hovered");
    assert_eq!(ok_json["staged"], true);
    let vid = ok_json["variationId"]
        .as_str()
        .expect("variationId")
        .to_string();

    // Confirm StagingSet has the proposal AND live pc/card.pc is still untouched (non-destructive!)
    let obs = store.observe(&sid).expect("observe");
    assert_eq!(obs.staging.proposals.len(), 1);
    assert_eq!(obs.staging.proposals[0].id, vid);
    let (_, files_before_apply) = store.list_pc_files(&sid).expect("list pc files");
    assert!(files_before_apply["card.pc"].contains("Before"));

    // 3. One-click user approval via session_apply_variation applies pc/card.pc cleanly
    let apply_resp = mcp::handle_rpc(
        store.clone(),
        json!({
            "jsonrpc": "2.0",
            "id": 21,
            "method": "tools/call",
            "params": {
                "name": "session_apply_variation",
                "arguments": {
                    "sessionId": sid,
                    "variationId": vid
                }
            }
        }),
    )
    .await;
    let _ = parse_tool_json(&apply_resp);
    let (_, files_after_apply) = store.list_pc_files(&sid).expect("list pc files after apply");
    assert!(
        files_after_apply["card.pc"].contains("After"),
        "expected applied pc/card.pc to contain 'After', got: {}",
        files_after_apply["card.pc"]
    );

    // 4. Verify opt-in trajectory JSONL record
    let lines = std::fs::read_to_string(&traj_path).expect("read trajectory jsonl");
    let parsed_lines: Vec<TrajectoryRecord> = lines
        .lines()
        .map(|l| serde_json::from_str(l).expect("parse trajectory jsonl line"))
        .collect();
    assert_eq!(parsed_lines.len(), 1);
    assert_eq!(parsed_lines[0].request, "Add an accent hover border to Card");
    assert_eq!(parsed_lines[0].path.as_deref(), Some("card.pc"));
    assert!(
        parsed_lines[0]
            .before_pc
            .as_deref()
            .is_some_and(|s| s.contains("Before"))
    );
    assert!(parsed_lines[0].after_pc.contains("After"));
}

#[tokio::test]
async fn paperclip_verify_captures_filmstrip_png_and_supports_standalone_files() {
    use dotwork_server::{CapturedFrame, CaptureOutput, CapturePlan, FrameRenderer};
    use image::{DynamicImage, ImageFormat, Rgba, RgbaImage};
    use std::io::Cursor;

    fn solid_png(rgb: [u8; 3]) -> Vec<u8> {
        let img = RgbaImage::from_pixel(48, 36, Rgba([rgb[0], rgb[1], rgb[2], 255]));
        let mut out = Vec::new();
        DynamicImage::ImageRgba8(img)
            .write_to(&mut Cursor::new(&mut out), ImageFormat::Png)
            .unwrap();
        out
    }

    struct VerifyTestRenderer;
    impl FrameRenderer for VerifyTestRenderer {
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
                            png_bytes: solid_png([40 + (i as u8) * 60, 120, 200]),
                        })
                        .collect(),
                    _ => vec![CapturedFrame {
                        label: "single".into(),
                        png_bytes: solid_png([80, 180, 160]),
                    }],
                };
                let (sheet, metrics) = dotwork_server::stitch_contact_sheet(&frames, 160)?;
                Ok(CaptureOutput {
                    frames,
                    contact_sheet_png: Some(sheet),
                    metrics: Some(metrics),
                    source: "headless-verify".into(),
                    layout_report: None,
                })
            })
        }
    }

    let store = SessionStore::with_renderer(
        LlmDesignerProvider::from_env(),
        AutoVisionProvider::disabled(),
        Some(std::sync::Arc::new(VerifyTestRenderer)),
        false,
    );
    let (sid, _, _) = store
        .open_session(OpenSessionInput {
            title: Some("Visual Verify".into()),
            ..Default::default()
        })
        .expect("open");

    let tmp = tempfile::tempdir().expect("tempdir");
    let traj_path = tmp.path().join("traj.jsonl");

    // 1. Live visual filmstrip capture + trajectory screenshot persistence
    let resp = mcp::handle_rpc(
        store.clone(),
        json!({
            "jsonrpc": "2.0",
            "id": 30,
            "method": "tools/call",
            "params": {
                "name": "paperclip_verify",
                "arguments": {
                    "sessionId": sid,
                    "path": "pill.pc",
                    "source": "target html\npublic component Pill { render span root { text \"OK\" } }\n",
                    "times": [0.0, 0.5, 1.0],
                    "request": "Create Pill component",
                    "trajectoryPath": traj_path.to_string_lossy()
                }
            }
        }),
    )
    .await;
    let payload = parse_tool_json(&resp);
    assert_eq!(payload["valid"], true);
    assert_eq!(payload["imageSource"], "headless-verify");
    assert_eq!(resp["result"]["content"][1]["type"], "image");
    assert_eq!(resp["result"]["content"][1]["mimeType"], "image/png");

    let rec_line = std::fs::read_to_string(&traj_path).expect("read traj");
    let rec: TrajectoryRecord = serde_json::from_str(rec_line.trim()).expect("parse rec");
    let shot = rec.screenshot_path.expect("screenshotPath saved");
    assert!(std::path::Path::new(&shot).exists(), "screenshot missing at {shot}");

    // 2. Standalone (session-less) multi-file verification using inline `files`
    let standalone = mcp::handle_rpc(
        store,
        json!({
            "jsonrpc": "2.0",
            "id": 31,
            "method": "tools/call",
            "params": {
                "name": "paperclip_verify",
                "arguments": {
                    "path": "card.pc",
                    "files": {
                        "tokens.pc": "public token brand = #52ffd8\n"
                    },
                    "source": "target html\nimport \"./tokens.pc\" as t\npublic component Card { render div root { style { color: t.brand } } }\n"
                }
            }
        }),
    )
    .await;
    let standalone_json = parse_tool_json(&standalone);
    assert_eq!(standalone_json["valid"], true, "{standalone_json}");
    assert_eq!(standalone_json["lowerSummary"]["componentCount"], 1);
}

#[tokio::test]
async fn mcp_auto_resolves_sole_open_session_when_session_id_omitted_and_rejects_ambiguous() {
    let store = make_store();
    let open1 = mcp::handle_rpc(
        store.clone(),
        json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "tools/call",
            "params": { "name": "session_open", "arguments": { "title": "Zen Board" } }
        }),
    )
    .await;
    let sid1 = parse_tool_json(&open1)["sessionId"]
        .as_str()
        .expect("sessionId")
        .to_string();

    // Calling dotwork_context WITHOUT sessionId resolves to the sole active session cleanly.
    let ctx_resp = mcp::handle_rpc(
        store.clone(),
        json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": "tools/call",
            "params": { "name": "dotwork_context", "arguments": {} }
        }),
    )
    .await;
    assert_ne!(ctx_resp["result"]["isError"], true, "expected auto-resolved session: {ctx_resp}");
    let ctx_json = parse_tool_json(&ctx_resp);
    assert_eq!(ctx_json["sessionId"], sid1);

    // Opening a second session makes omitting sessionId ambiguous -> actionable error listing both!
    let _open2 = mcp::handle_rpc(
        store.clone(),
        json!({
            "jsonrpc": "2.0",
            "id": 3,
            "method": "tools/call",
            "params": { "name": "session_open", "arguments": { "title": "Second Board" } }
        }),
    )
    .await;
    let ambig_resp = mcp::handle_rpc(
        store,
        json!({
            "jsonrpc": "2.0",
            "id": 4,
            "method": "tools/call",
            "params": { "name": "dotwork_context", "arguments": {} }
        }),
    )
    .await;
    assert_eq!(ambig_resp["result"]["isError"], true, "expected ambiguity error: {ambig_resp}");
    let msg = ambig_resp["result"]["content"][0]["text"].as_str().unwrap_or("");
    assert!(
        msg.contains("2 active sessions") && msg.contains(&sid1),
        "expected actionable session list, got: {msg}"
    );
}
