//! All-Terrain 13-Tool MCP & AI Seams Torture Suite (Phase 2.5).
//!
//! Exercises the canonical 13-tool `--profile coding` surface end-to-end against hostile,
//! real-world failure terrains:
//! - Exact 13-tool lockfile surface & `--profile studio` opt-in
//! - Lossless `dotwork_project_html` -> `dotwork_apply_slices(format: "html")` (0% attrition of
//!   `@frame`, `style extends`, `transition`)
//! - `ScopedAgent` & `Commenter` policy containment (blocks `.tsx`/`.js` writes & `EditCode`)
//! - 2-strike `StallBreaker` + multi-pass `Diagnostic.fix` (`computeHeal`) + candidate loopback
//!   headless Chrome capture (`layoutReport`, `layoutPassed`, zero stale `cached-preview`)
//! - Unread human canvas pin -> `_meta.inbox` piggyback -> `dotwork_reply` (never auto-resolves)
//! - Cross-file `dotwork_refactor`, `dotwork_take`, `dotwork_kit`, `dotwork_import_html`,
//!   `dotwork_point`, and `dotwork_context` (`liveAstMap` + `targetSchemas`).

use std::sync::Arc;

use dotwork_server::designer::LlmDesignerProvider;
use dotwork_server::mcp;
use dotwork_server::room::{CallContext, ThreadAnchor, ThreadStatus, ToolPolicy};
use dotwork_server::sessions::{OpenSessionInput, SessionStore};
use dotwork_server::vision::AutoVisionProvider;
use dotwork_server::{Actor, ParticipantKind};
use serde_json::{json, Value};

fn make_store() -> Arc<SessionStore> {
    SessionStore::new(
        LlmDesignerProvider::from_env(),
        AutoVisionProvider::from_env(),
        false,
    )
}

async fn call_tool(
    store: &Arc<SessionStore>,
    ctx: CallContext,
    id: u64,
    name: &str,
    arguments: Value,
) -> Value {
    mcp::handle_rpc_with_context(
        store.clone(),
        ctx,
        json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": "tools/call",
            "params": { "name": name, "arguments": arguments }
        }),
    )
    .await
}

fn parse_reply_json(rpc: &Value) -> Value {
    let text = rpc["result"]["content"][0]["text"]
        .as_str()
        .expect("tool text block");
    serde_json::from_str(text).unwrap_or_else(|e| panic!("invalid json `{text}`: {e}"))
}

#[tokio::test]
async fn terrain_a_coding_profile_wire_surface_and_studio_opt_in() {
    let store = make_store();
    let coding_res = mcp::handle_rpc_with_context(
        store.clone(),
        CallContext::mcp_agent("claude", "Claude", "conn-1", ToolPolicy::Owner),
        json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list", "params": {} }),
    )
    .await;
    let coding_tools = coding_res["result"]["tools"].as_array().unwrap();
    let coding_names: Vec<&str> = coding_tools
        .iter()
        .filter_map(|t| t["name"].as_str())
        .collect();
    assert_eq!(coding_names, dotwork_mcp_schema::CODING_TOOL_NAMES);

    let studio_res = mcp::handle_rpc_with_context(
        store,
        CallContext::mcp_agent("claude", "Claude", "conn-2", ToolPolicy::Owner)
            .with_profile(dotwork_mcp_schema::ToolProfile::Studio),
        json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list", "params": {} }),
    )
    .await;
    let studio_tools = studio_res["result"]["tools"].as_array().unwrap();
    let studio_names: Vec<&str> = studio_tools
        .iter()
        .filter_map(|t| t["name"].as_str())
        .collect();
    assert!(studio_names.len() > 25, "studio profile should expose full suite");
    assert!(studio_names.contains(&"session_observe"));
    assert!(studio_names.contains(&"dotwork_verify"));
    // Dead/duplicate tools must stay deleted even in Studio profile.
    for retired in [
        "dotwork_commands",
        "session_export_dotwork",
        "project_apply_style",
        "project_conversation_append",
    ] {
        assert!(
            !studio_names.contains(&retired),
            "retired tool {retired} leaked back into studio profile"
        );
    }
}

#[tokio::test]
async fn terrain_b_lossless_html_lens_roundtrip_zero_attrition_live() {
    let tmp = tempfile::tempdir().unwrap();
    let pc_dir = tmp.path().join("pc");
    std::fs::create_dir_all(&pc_dir).unwrap();
    std::fs::write(
        pc_dir.join("tokens.pc"),
        "target any\npublic token bg = #0f172a\npublic token ink = #f8fafc\npublic token pad = 16px\npublic style card {\n  borderRadius: 12px\n  border: 1px solid #334155\n}\n",
    )
    .unwrap();
    let rich_card = r#"target html
import "./tokens.pc" as theme

/**
 * @frame(x: 40, y: 40, width: 380, height: 220)
 */
public component PricingCard {
  render article root {
    style extends theme.card {
      background: theme.bg
      color: theme.ink
      padding: theme.pad
      transition: transform 200ms ease
    }
    h2 heading {
      text title "Starter Plan"
    }
  }
}
"#;
    std::fs::write(pc_dir.join("app.pc"), rich_card).unwrap();

    let store = make_store();
    let (sid, _, _) = store
        .open_session(OpenSessionInput {
            source_path: Some(pc_dir.join("app.pc")),
            ..Default::default()
        })
        .expect("open session");

    let ctx = CallContext::mcp_agent("claude", "Claude", "conn-lens", ToolPolicy::Owner);

    // 1. Project to data-pc-id HTML via dotwork_project_html
    let proj_rpc = call_tool(
        &store,
        ctx.clone(),
        1,
        "dotwork_project_html",
        json!({ "sessionId": sid, "path": "app.pc", "component": "PricingCard" }),
    )
    .await;
    assert_eq!(proj_rpc["result"]["isError"], false, "{proj_rpc}");
    let proj = parse_reply_json(&proj_rpc);
    let html = proj["html"].as_str().expect("projected html");
    assert!(html.contains("data-pc-id"), "projected html missing data-pc-id: {html}");
    assert!(html.contains("Starter Plan"));

    // 2. Edit projected HTML and apply through live dotwork_apply_slices(format: "html")
    let edited_html = html.replace("Starter Plan", "Pro Studio Plan");
    let apply_rpc = call_tool(
        &store,
        ctx,
        2,
        "dotwork_apply_slices",
        json!({
            "sessionId": sid,
            "file": "app.pc",
            "slices": [{
                "name": "PricingCard",
                "format": "html",
                "source": edited_html
            }]
        }),
    )
    .await;
    assert_eq!(apply_rpc["result"]["isError"], false, "{apply_rpc}");
    let apply_json = parse_reply_json(&apply_rpc);
    assert_eq!(apply_json["outcomes"][0]["losslessLens"], true, "{apply_json}");

    // 3. Assert 0% attrition of @frame, style extends, and transition!
    let updated_pc = store.read_pc_file(&sid, "app.pc").unwrap().unwrap();
    assert!(updated_pc.contains("Pro Studio Plan"), "text edit lost:\n{updated_pc}");
    assert!(updated_pc.contains("@frame(x: 40, y: 40, width: 380, height: 220)"), "@frame lost:\n{updated_pc}");
    assert!(updated_pc.contains("style extends theme.card"), "style extends lost:\n{updated_pc}");
    assert!(updated_pc.contains("transition:"), "transition lost:\n{updated_pc}");
}

#[tokio::test]
async fn terrain_c_scoped_agent_and_commenter_containment_blocks_escapes() {
    let store = make_store();
    let (sid, _, _) = store
        .open_session(OpenSessionInput {
            title: Some("Containment Test".into()),
            ..Default::default()
        })
        .unwrap();

    let scoped = CallContext::mcp_agent("bot", "Bot", "conn-scoped", ToolPolicy::ScopedAgent);
    // ScopedAgent MUST be blocked from non-.pc files in dotwork_apply_slices
    let bad_tsx = call_tool(
        &store,
        scoped.clone(),
        1,
        "dotwork_apply_slices",
        json!({
            "sessionId": sid,
            "file": "../src/App.tsx",
            "slices": [{ "name": "Evil", "format": "pc", "source": "public component Evil { render div { text \"x\" } }" }]
        }),
    )
    .await;
    assert_eq!(bad_tsx["result"]["isError"], true, "ScopedAgent escaped .pc containment!");

    // ScopedAgent MUST be blocked from EditCode (`dotwork_scaffold_engine`)
    let bad_engine = call_tool(
        &store,
        scoped.clone(),
        2,
        "dotwork_scaffold_engine",
        json!({ "sessionId": sid, "name": "pwn-engine" }),
    )
    .await;
    assert_eq!(bad_engine["result"]["isError"], true, "ScopedAgent called EditCode tool!");

    // ScopedAgent IS allowed to write valid `.pc` via dotwork_apply_slices
    let ok_pc = call_tool(
        &store,
        scoped,
        3,
        "dotwork_apply_slices",
        json!({
            "sessionId": sid,
            "file": "safe.pc",
            "target": "html",
            "slices": [{
                "name": "SafeBadge",
                "format": "pc",
                "source": "public component SafeBadge { render div { text \"Safe\" } }"
            }]
        }),
    )
    .await;
    assert_eq!(ok_pc["result"]["isError"], false, "{ok_pc}");

    // Commenter MUST be blocked from UI writes but allowed to inspect & reply
    let commenter = CallContext::mcp_agent("reviewer", "Reviewer", "conn-rev", ToolPolicy::Commenter);
    let blocked_edit = call_tool(
        &store,
        commenter.clone(),
        4,
        "dotwork_apply_slices",
        json!({
            "sessionId": sid,
            "file": "safe.pc",
            "slices": [{ "name": "SafeBadge", "format": "pc", "source": "public component SafeBadge { render div { text \"No\" } }" }]
        }),
    )
    .await;
    assert_eq!(blocked_edit["result"]["isError"], true);

    let ok_reply = call_tool(
        &store,
        commenter,
        5,
        "dotwork_reply",
        json!({ "sessionId": sid, "action": "post", "threadId": "main", "text": "Looks good!" }),
    )
    .await;
    assert_eq!(ok_reply["result"]["isError"], false, "{ok_reply}");
}

#[tokio::test]
async fn terrain_d_stall_breaker_receipt_and_candidate_visual_oracle() {
    let tmp = tempfile::tempdir().unwrap();
    let pc_dir = tmp.path().join("pc");
    std::fs::create_dir_all(&pc_dir).unwrap();
    std::fs::write(
        pc_dir.join("tokens.pc"),
        "target any\npublic token surface = #0f172a\npublic token accent = #6366f1\npublic token ink = #f8fafc\n",
    )
    .unwrap();
    std::fs::write(
        pc_dir.join("app.pc"),
        "target html\nimport \"./tokens.pc\" as t\npublic component Hero {\n  render div root {\n    style { background: t.surface; color: t.ink; padding: 20px }\n    text \"Committed\"\n  }\n}\n",
    )
    .unwrap();

    let store = make_store();
    let (sid, _, _) = store
        .open_session(OpenSessionInput {
            source_path: Some(pc_dir.join("app.pc")),
            ..Default::default()
        })
        .unwrap();
    let ctx = CallContext::mcp_agent("claude", "Claude", "conn-verify", ToolPolicy::Owner);

    let broken = "target html\nimport \"./tokens.pc\" as t\npublic component Hero {\n  render div root {\n    style { background: t.surfce; color: t.ink; padding: 20px }\n    text \"Broken\"\n  }\n}\n";

    // Strike 1: invalid, receipt valid=false, no stallDirective yet
    let s1 = parse_reply_json(
        &call_tool(
            &store,
            ctx.clone(),
            1,
            "dotwork_verify",
            json!({ "sessionId": sid, "path": "app.pc", "source": broken }),
        )
        .await,
    );
    assert_eq!(s1["valid"], false);
    assert_eq!(s1["verificationReceipt"]["valid"], false);
    assert!(s1.get("stallDirective").is_none());

    // Strike 2: exact same error -> stallDirective fires!
    let s2 = parse_reply_json(
        &call_tool(
            &store,
            ctx.clone(),
            2,
            "dotwork_verify",
            json!({ "sessionId": sid, "path": "app.pc", "source": broken }),
        )
        .await,
    );
    assert_eq!(s2["valid"], false);
    assert!(
        s2["stallDirective"]
            .as_str()
            .is_some_and(|m| m.contains("Stall circuit-breaker")),
        "expected stallDirective on 2nd identical failure: {s2}"
    );

    // Heal with computeHeal=true -> multi-pass Diagnostic.fix heals `t.surfce` -> `t.surface`!
    let healed = parse_reply_json(
        &call_tool(
            &store,
            ctx.clone(),
            3,
            "dotwork_verify",
            json!({ "sessionId": sid, "path": "app.pc", "source": broken, "computeHeal": true }),
        )
        .await,
    );
    assert_eq!(healed["valid"], true, "{healed}");
    assert_eq!(healed["verificationReceipt"]["valid"], true);
    assert_ne!(
        healed["verificationReceipt"]["contentSha256"],
        s1["verificationReceipt"]["contentSha256"],
        "receipt content hash must change when candidate bytes change"
    );
    let healed_src = healed["fixedSource"].as_str().expect("fixedSource");
    assert!(healed_src.contains("t.surface"));

    // Candidate visual verification: renders uncommitted candidate via loopback Chrome + layoutReport
    let vis_rpc = call_tool(
        &store,
        ctx,
        4,
        "dotwork_verify",
        json!({ "sessionId": sid, "path": "app.pc", "source": healed_src, "visual": true }),
    )
    .await;
    assert_eq!(vis_rpc["result"]["isError"], false, "{vis_rpc}");
    let vis = parse_reply_json(&vis_rpc);
    assert_ne!(vis["imageSource"], "cached-preview", "NEVER return stale cached-preview for candidate!");
    if vis["visualAvailable"] == true {
        assert_eq!(vis["imageSource"], "headless-chrome-candidate");
        assert!(vis["layoutReport"].is_object(), "server Chrome must emit layoutReport: {vis}");
        assert_eq!(vis["layoutPassed"], true);
    }
}

#[tokio::test]
async fn terrain_e_and_f_inbox_pin_non_autoresolve_and_all_remaining_coding_tools() {
    let tmp = tempfile::tempdir().unwrap();
    let pc_dir = tmp.path().join("pc");
    std::fs::create_dir_all(&pc_dir).unwrap();
    std::fs::write(
        pc_dir.join("card.pc"),
        "target html\npublic component OldCard {\n  render div root {\n    style { padding: 16px }\n    text \"Card\"\n  }\n}\n",
    )
    .unwrap();
    std::fs::write(
        pc_dir.join("app.pc"),
        "target html\nimport \"./card.pc\" as c\npublic component App {\n  render div page {\n    c.OldCard {}\n  }\n}\n",
    )
    .unwrap();

    let store = make_store();
    let (sid, _, _) = store
        .open_session(OpenSessionInput {
            source_path: Some(pc_dir.join("app.pc")),
            ..Default::default()
        })
        .unwrap();

    // Human creates an anchored canvas pin thread
    let human = Actor::new("human:craig", ParticipantKind::Human, "Craig");
    let (pin_thread, _) = store
        .create_room_thread(
            &sid,
            None,
            Some(ThreadAnchor::Html {
                file: "app.pc".into(),
                component: "App".into(),
                source_id_hint: None,
                instance_path: None,
                element_label: Some("page".into()),
                local_uv: [0.5, 0.5],
                world_fallback: [100.0, 100.0],
                orphaned: false,
            }),
            human,
            Some("Make the card spacing tighter".into()),
            None,
        )
        .unwrap();

    let ctx = CallContext::mcp_agent("claude", "Claude", "conn-full", ToolPolicy::Owner);

    // 1. Agent calls dotwork_inspect -> receives `_meta.inbox` piggyback automatically!
    let insp_rpc = call_tool(
        &store,
        ctx.clone(),
        1,
        "dotwork_inspect",
        json!({ "sessionId": sid, "path": "app.pc", "includeSource": true }),
    )
    .await;
    assert_eq!(insp_rpc["result"]["isError"], false, "{insp_rpc}");
    assert_eq!(insp_rpc["result"]["_meta"]["inbox"]["unreadThreads"], 1, "{insp_rpc}");
    assert_eq!(insp_rpc["result"]["_meta"]["inbox"]["latestThreadId"], pin_thread.id);

    // 2. Agent replies via dotwork_reply -> pin stays OPEN (never auto-resolved) AND `_meta.inbox` clears!
    let reply_rpc = call_tool(
        &store,
        ctx.clone(),
        2,
        "dotwork_reply",
        json!({
            "sessionId": sid,
            "action": "post",
            "threadId": pin_thread.id,
            "text": "Tightened spacing to 12px!"
        }),
    )
    .await;
    assert_eq!(reply_rpc["result"]["isError"], false, "{reply_rpc}");
    let threads = store.list_room_threads(&sid, Some(ThreadStatus::Open)).unwrap();
    assert!(
        threads.iter().any(|t| t.id == pin_thread.id && t.status == ThreadStatus::Open),
        "dotwork_reply must NEVER auto-resolve a human canvas pin"
    );
    let insp2 = call_tool(
        &store,
        ctx.clone(),
        3,
        "dotwork_inspect",
        json!({ "sessionId": sid, "path": "app.pc" }),
    )
    .await;
    assert!(
        insp2["result"].get("_meta").is_none(),
        "inbox header should clear once latest message is agent reply: {insp2}"
    );

    // 3. dotwork_context returns liveAstMap + targetSchemas
    let ctx_json = parse_reply_json(
        &call_tool(
            &store,
            ctx.clone(),
            4,
            "dotwork_context",
            json!({ "sessionId": sid, "target": "html" }),
        )
        .await,
    );
    assert!(ctx_json["liveAstMap"].is_object());
    assert!(ctx_json["targetSchemas"].is_array());

    // 4. dotwork_refactor cross-file renameComponent updates BOTH card.pc AND app.pc!
    let ref_rpc = call_tool(
        &store,
        ctx.clone(),
        5,
        "dotwork_refactor",
        json!({
            "sessionId": sid,
            "op": "renameComponent",
            "file": "card.pc",
            "oldName": "OldCard",
            "newName": "MetricCard"
        }),
    )
    .await;
    assert_eq!(ref_rpc["result"]["isError"], false, "{ref_rpc}");
    assert!(store.read_pc_file(&sid, "card.pc").unwrap().unwrap().contains("MetricCard"));
    assert!(store.read_pc_file(&sid, "app.pc").unwrap().unwrap().contains("c.MetricCard"));

    // 5. dotwork_take lifecycle (create -> status -> discard)
    let tk_create = call_tool(
        &store,
        ctx.clone(),
        6,
        "dotwork_take",
        json!({ "sessionId": sid, "action": "create", "refName": "take/agent/exp1" }),
    )
    .await;
    assert_eq!(tk_create["result"]["isError"], false, "{tk_create}");
    let tk_status = call_tool(
        &store,
        ctx.clone(),
        7,
        "dotwork_take",
        json!({ "sessionId": sid, "action": "status", "refName": "take/agent/exp1" }),
    )
    .await;
    assert_eq!(tk_status["result"]["isError"], false, "{tk_status}");
    let tk_discard = call_tool(
        &store,
        ctx.clone(),
        8,
        "dotwork_take",
        json!({ "sessionId": sid, "action": "discard", "refName": "take/agent/exp1" }),
    )
    .await;
    assert_eq!(tk_discard["result"]["isError"], false, "{tk_discard}");

    // 6. dotwork_kit, dotwork_import_html, dotwork_point
    let kit_list = call_tool(&store, ctx.clone(), 9, "dotwork_kit", json!({ "action": "list" })).await;
    assert_eq!(kit_list["result"]["isError"], false);
    let imp = call_tool(
        &store,
        ctx.clone(),
        10,
        "dotwork_import_html",
        json!({ "sessionId": sid, "html": "<div class=\"p-4 rounded-lg\">Hello</div>", "component": "Banner" }),
    )
    .await;
    assert_eq!(imp["result"]["isError"], false, "{imp}");
    let pt = call_tool(
        &store,
        ctx,
        11,
        "dotwork_point",
        json!({ "sessionId": sid, "file": "app.pc", "component": "App", "label": "Look here" }),
    )
    .await;
    assert_eq!(pt["result"]["isError"], false, "{pt}");
}
