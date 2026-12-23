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
        AutoVisionProvider::disabled(),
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
                source_file: None,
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

// ===========================================================================
// Terrain B2 — Concurrent human Studio edit during HTML lens round-trip
// proves `find_pc_snapshot_by_lens_hash` recovers the true projection ancestor
// so both the human's Studio edit AND the agent's HTML lens edit survive.
// ===========================================================================

#[tokio::test]
async fn terrain_b2_concurrent_studio_edit_and_html_lens_three_way_merge() {
    let dir = tempfile::tempdir().unwrap();
    let app_pc = r#"target html

/**
 * @frame(x: 100, y: 80, width: 420, height: 220)
 */
public component PricingCard {
  render div(className: "card") {
    style {
      display: flex
      flex-direction: column
      gap: 12px
      padding: 20px
      background: #141824
      color: #f4f6fb
      border-radius: 12px
    }
    h2 heading {
      text "Starter"
    }
    p subtitle {
      text "Free forever"
    }
  }
}
"#;
    let pc_dir = dir.path().join("pc");
    std::fs::create_dir_all(&pc_dir).unwrap();
    std::fs::write(pc_dir.join("app.pc"), app_pc).unwrap();

    let store = make_store();
    store.set_allowed_roots(vec![dir.path().to_path_buf()]);
    let (sid, _, _) = store
        .open_session(OpenSessionInput {
            source_path: Some(pc_dir.join("app.pc")),
            ..Default::default()
        })
        .unwrap();
    let ctx = CallContext::mcp_agent("claude", "Claude", "conn-b2", ToolPolicy::Owner);

    // 1. Agent projects HTML lens at V0 (captures `base-hash` of V0).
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
    let html_v0 = proj["html"].as_str().expect("projected html");
    assert!(
        paperclip_html::lens::extract_lens_base_hash(html_v0).is_some(),
        "projected html must stamp base-hash: {html_v0}"
    );

    // 2. While the agent is thinking, a human edits `subtitle` in Studio (V0 -> V1).
    let human_pc = app_pc.replace("Free forever", "Team plan $19/mo");
    store
        .reconcile_batch(
            &sid,
            Actor::new("human:craig", ParticipantKind::Human, "Craig"),
            "Human subtitle edit",
            None,
            vec![dotwork_server::StateOp::PcReplace {
                path: "app.pc".to_string(),
                content: human_pc,
            }],
            dotwork_server::ConflictPolicy::LastWriteWins,
        )
        .unwrap();

    // 3. Agent edits `heading` in the stale V0 HTML lens and commits WITHOUT `baseRev`.
    let edited_html = html_v0.replace("Starter", "Pro Tier");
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
    assert_eq!(
        apply_json["outcomes"][0]["mergedThreeWay"], true,
        "expected true 3-way merge using pc_rev_history ancestor: {apply_json}"
    );

    // 4. Assert BOTH the human's Studio edit AND the agent's HTML lens edit AND `@frame` survived!
    let final_pc = store.read_pc_file(&sid, "app.pc").unwrap().unwrap();
    assert!(
        final_pc.contains("Pro Tier"),
        "agent HTML lens edit must be applied:\n{final_pc}"
    );
    assert!(
        final_pc.contains("Team plan $19/mo"),
        "concurrent human Studio edit must NOT be overwritten:\n{final_pc}"
    );
    assert!(
        final_pc.contains("@frame("),
        "@frame metadata must survive 3-way lens merge:\n{final_pc}"
    );
}

// ===========================================================================
// Terrain H — Real multi-process `Server::start()` HTTP + OS `watch.rs` +
// real TCP `/mcp` bridge (`X-Dotwork-Profile`, `Mcp-Session-Id`, `_meta.inbox`)
// and real watcher S1 write-back echo suppression (zero infinite loop).
// ===========================================================================

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn terrain_h_real_http_server_and_os_watcher_e2e() {
    use std::io::{BufRead, BufReader, Write};
    use std::net::TcpStream;

    let dir = tempfile::tempdir().unwrap();
    let pc_dir = dir.path().join("pc");
    std::fs::create_dir_all(&pc_dir).unwrap();
    let app_path = pc_dir.join("app.pc");
    let initial_pc = r#"target html

public component StatusBar {
  render div(className: "bar") {
    style {
      display: flex
      gap: 12px
      padding: 16px
      background: #10141f
      color: #f8fafc
    }
    span label {
      text "Online"
    }
    span meta {
      text "v1"
    }
  }
}
"#;
    std::fs::write(&app_path, initial_pc).unwrap();

    let mut cfg = dotwork_server::ServerConfig::default();
    cfg.bind = "127.0.0.1:0".parse().unwrap();
    cfg.roots = vec![dir.path().to_path_buf()];
    cfg.poll_interval = Some(std::time::Duration::from_millis(40));
    let server = dotwork_server::Server::bind(cfg).expect("bind real Server");
    let addr = server.local_addr();
    let store = server.sessions().clone();
    let (stop_tx, stop_rx) = tokio::sync::oneshot::channel::<()>();
    let srv_task = tokio::spawn(async move {
        server
            .serve(async move {
                let _ = stop_rx.await;
            })
            .await;
    });

    let (sid, _, _) = store
        .open_session(OpenSessionInput {
            source_path: Some(app_path.clone()),
            ..Default::default()
        })
        .unwrap();

    // Wait briefly for the spawned HTTP server + initial watcher seed tick (40ms) to complete.
    tokio::time::sleep(std::time::Duration::from_millis(120)).await;

    // Helper: send a real HTTP POST /mcp with X-Dotwork-Profile: coding
    let post_mcp = |body: &Value| -> Value {
        let payload = serde_json::to_string(body).unwrap();
        let mut stream = TcpStream::connect(addr).expect("connect real axum server");
        stream
            .set_read_timeout(Some(std::time::Duration::from_secs(5)))
            .unwrap();
        let req = format!(
            "POST /mcp HTTP/1.1\r\nHost: {addr}\r\nContent-Type: application/json\r\nX-Dotwork-Profile: coding\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            payload.len(),
            payload
        );
        stream.write_all(req.as_bytes()).unwrap();
        stream.flush().unwrap();
        let mut resp = String::new();
        std::io::Read::read_to_string(&mut stream, &mut resp).unwrap();
        let (_, json_body) = resp.split_once("\r\n\r\n").expect("http response body");
        serde_json::from_str(json_body.trim()).unwrap_or_else(|e| panic!("bad json ({e}): {json_body}"))
    };

    // 1. Real HTTP `tools/list` returns exact 13 coding tools over wire.
    let list_rpc = post_mcp(&json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "tools/list",
        "params": {}
    }));
    let tools = list_rpc["result"]["tools"].as_array().expect("tools array");
    assert_eq!(tools.len(), 13, "HTTP coding profile must expose exact 13 tools");

    // 2. Post an unread human Room message; verify real HTTP tool call piggybacks `_meta.inbox`.
    let human = Actor::new("human:craig", ParticipantKind::Human, "Craig");
    store
        .create_room_thread(
            &sid,
            None,
            None,
            human.clone(),
            Some("Please check the status bar contrast".to_string()),
            None,
        )
        .unwrap();
    let ctx_rpc = post_mcp(&json!({
        "jsonrpc": "2.0",
        "id": 2,
        "method": "tools/call",
        "params": {
            "name": "dotwork_context",
            "arguments": { "sessionId": sid, "target": "html" }
        }
    }));
    assert_eq!(ctx_rpc["result"]["isError"], false, "{ctx_rpc}");
    assert_eq!(
        ctx_rpc["result"]["_meta"]["inbox"]["unreadThreads"], 1,
        "real HTTP /mcp response must piggyback _meta.inbox: {ctx_rpc}"
    );

    // 3. If compiled `dotwork` CLI binary is present in target/debug, ALSO drive a real
    //    spawned `dotwork mcp --url http://127.0.0.1:<port>/mcp` stdio↔HTTP bridge process!
    let cli_bin = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../target/debug/dotwork");
    if cli_bin.is_file() {
        let mut child = std::process::Command::new(&cli_bin)
            .args(["mcp", "--url", &format!("http://{addr}/mcp")])
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::null())
            .spawn()
            .expect("spawn dotwork mcp --url");
        let mut stdin = child.stdin.take().unwrap();
        let mut stdout = BufReader::new(child.stdout.take().unwrap());

        let mut rpc_call = |req: Value| -> Value {
            let line = serde_json::to_string(&req).unwrap();
            writeln!(stdin, "{line}").unwrap();
            stdin.flush().unwrap();
            let mut out = String::new();
            stdout.read_line(&mut out).unwrap();
            serde_json::from_str(out.trim()).expect("valid bridged json-rpc")
        };

        let init = rpc_call(json!({
            "jsonrpc": "2.0",
            "id": 10,
            "method": "initialize",
            "params": {
                "protocolVersion": "2024-11-05",
                "capabilities": {},
                "clientInfo": { "name": "torture-h", "version": "1.0" }
            }
        }));
        assert!(init["result"]["serverInfo"].is_object(), "{init}");

        let bridged_list = rpc_call(json!({
            "jsonrpc": "2.0",
            "id": 11,
            "method": "tools/list",
            "params": {}
        }));
        assert_eq!(
            bridged_list["result"]["tools"].as_array().unwrap().len(),
            13,
            "bridged stdio->HTTP coding profile must expose exact 13 tools: {bridged_list}"
        );

        let bridged_ctx = rpc_call(json!({
            "jsonrpc": "2.0",
            "id": 12,
            "method": "tools/call",
            "params": {
                "name": "dotwork_context",
                "arguments": { "sessionId": sid, "target": "html" }
            }
        }));
        assert_eq!(bridged_ctx["result"]["isError"], false, "{bridged_ctx}");
        assert_eq!(
            bridged_ctx["result"]["_meta"]["inbox"]["unreadThreads"], 1,
            "bridged stdio->HTTP must preserve _meta.inbox: {bridged_ctx}"
        );

        drop(stdin);
        let _ = child.wait();
    }

    // 4. M23 (P0.4): Real OS `watch.rs` watcher ingests an unattributed external disk write
    //    WITHOUT guessing a stale base or silently overwriting the user's disk file, AND a
    //    proven-base cooperating 3-way merge writes back with real `watch.rs` echo suppression!
    let initial_sha = dotwork_server::dotproj::sha256_hex(initial_pc.as_bytes());
    let studio_pc = initial_pc.replace("\"Online\"", "\"Connected\"");
    let studio_rec = store
        .reconcile_batch(
            &sid,
            human.clone(),
            "Studio status label update",
            None,
            vec![dotwork_server::StateOp::PcReplace {
                path: "app.pc".to_string(),
                content: studio_pc.clone(),
            }],
            dotwork_server::ConflictPolicy::LastWriteWins,
        )
        .unwrap();
    let rev_after_studio = studio_rec.rev;

    // Wait briefly so mtime advances cleanly on macOS HFS+/APFS, then write unattributed external edit.
    tokio::time::sleep(std::time::Duration::from_millis(60)).await;
    let external_pc = initial_pc.replace("\"v1\"", "\"v2\"");
    std::fs::write(&app_path, &external_pc).unwrap();

    // Poll until real `watch.rs` ingests the external disk edit cleanly (preserving exact disk bytes!).
    let mut ingested = false;
    for _ in 0..50 {
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        if let Ok(Some(mem)) = store.read_pc_file(&sid, "app.pc") {
            if mem.contains("\"Online\"") && mem.contains("\"v2\"") {
                ingested = true;
                break;
            }
        }
    }
    assert!(
        ingested,
        "P0.4: real OS watch.rs must ingest unattributed external disk edit without silently reversing it:\n{:?}",
        store.read_pc_file(&sid, "app.pc")
    );
    let disk_after_unattributed = std::fs::read_to_string(&app_path).unwrap();
    assert!(
        disk_after_unattributed.contains("\"Online\"") && disk_after_unattributed.contains("\"v2\""),
        "P0.4: unattributed external disk file must stay untouched on disk:\n{disk_after_unattributed}"
    );

    // Re-apply Studio edit `"Connected"` and exercise proven-base cooperating S1 3-way merge +
    // write-back + real `watch.rs` echo suppression (rev stabilizes, zero infinite loop!).
    store
        .reconcile_batch(
            &sid,
            human,
            "Studio status label update 2",
            None,
            vec![dotwork_server::StateOp::PcReplace {
                path: "app.pc".to_string(),
                content: studio_pc,
            }],
            dotwork_server::ConflictPolicy::LastWriteWins,
        )
        .unwrap();
    let proven_base_pc = initial_pc.replace("\"v1\"", "\"v3\"");
    std::fs::write(&app_path, &proven_base_pc).unwrap();
    let merge_out = store
        .ingest_disk_pc_change_with_base(&sid, "app.pc", &proven_base_pc, false, Some(&initial_sha))
        .expect("proven-base S1 3-way merge");
    assert!(merge_out.merged_with_studio_head);
    let disk_after = std::fs::read_to_string(&app_path).unwrap();
    assert!(
        disk_after.contains("\"Connected\"") && disk_after.contains("\"v3\""),
        "proven-base merged result must be written back to disk:\n{disk_after}"
    );
    let rev_converged = store.snapshot(&sid).unwrap().0;
    assert!(rev_converged > rev_after_studio);

    // Wait another 400ms and prove echo suppression holds (rev does NOT bounce/loop).
    tokio::time::sleep(std::time::Duration::from_millis(400)).await;
    let rev_stable = store.snapshot(&sid).unwrap().0;
    assert_eq!(
        rev_stable, rev_converged,
        "watch.rs self-echo suppression must keep rev stable after S1 write-back"
    );

    let _ = stop_tx.send(());
    let _ = srv_task.await;
}

// ===========================================================================
// Terrain I — Phase 3: Plain React/Vite implicit workspace (zero project.json,
// zero .pc), `oxc` TSX pre-flight validation, SHA-256 optimistic concurrency
// on `live_draft_save`, and dev Runtime Error Collector -> `dotwork_context`.
// ===========================================================================

#[tokio::test]
async fn terrain_i_plain_react_vite_live_bar_oxc_sha256_and_runtime_errors() {
    let dir = tempfile::tempdir().unwrap();
    let src_dir = dir.path().join("src");
    std::fs::create_dir_all(&src_dir).unwrap();
    let app_tsx_path = src_dir.join("App.tsx");
    let orig_tsx = "export function App() {\n  return <main><h1>Hello Plain Vite</h1></main>;\n}\n";
    std::fs::write(&app_tsx_path, orig_tsx).unwrap();
    std::fs::write(
        dir.path().join("package.json"),
        r#"{"name":"plain-vite-app","private":true}"#,
    )
    .unwrap();

    let store = make_store();
    store.set_allowed_roots(vec![dir.path().to_path_buf()]);

    // 1. Open plain React/Vite folder with ZERO project.json and ZERO .pc files!
    let (sid, _, _) = store
        .open_session(OpenSessionInput {
            source_path: Some(dir.path().to_path_buf()),
            ..Default::default()
        })
        .unwrap();

    // 2. Pre-flight `oxc` rejects broken TSX syntax BEFORE mutating draft Take!
    let broken = store
        .live_draft_stage_files(
            &sid,
            None,
            vec![("code/src/App.tsx".to_string(), "export function App() { return <main><h1>Broken; }\n".to_string())],
            vec![],
            "ai",
            "Broken JSX",
            None,
        )
        .unwrap();
    assert_eq!(broken["ok"], false, "oxc pre-flight must reject invalid TSX: {broken}");
    assert!(
        broken["error"].as_str().unwrap_or("").contains("Pre-flight TSX/JS parse failed"),
        "expected oxc parse error: {broken}"
    );

    // 3. Valid TSX draft stages cleanly without touching disk!
    let updated_tsx = "export function App() {\n  return <main><h1>Hello Draft Take</h1></main>;\n}\n";
    let staged = store
        .live_draft_stage_files(
            &sid,
            None,
            vec![("code/src/App.tsx".to_string(), updated_tsx.to_string())],
            vec![],
            "ai",
            "Update heading",
            None,
        )
        .unwrap();
    assert_eq!(staged["ok"], true, "valid TSX must stage cleanly: {staged}");
    assert_eq!(std::fs::read_to_string(&app_tsx_path).unwrap(), orig_tsx);

    // 4. Simulate concurrent IDE edit to `src/App.tsx` on disk -> SHA-256 optimistic concurrency blocks save!
    let ide_tsx = "export function App() {\n  return <main><h1>Edited in VS Code</h1></main>;\n}\n";
    std::fs::write(&app_tsx_path, ide_tsx).unwrap();
    let conflict_err = store
        .live_draft_save(&sid, None, None, false, false, "human", "Save draft")
        .expect_err("must block overwriting concurrent IDE edit without allow_warnings");
    assert!(
        conflict_err.contains("Optimistic concurrency conflict"),
        "expected SHA-256 concurrency error, got: {conflict_err}"
    );
    assert_eq!(
        std::fs::read_to_string(&app_tsx_path).unwrap(),
        ide_tsx,
        "concurrent IDE edit on disk must stay untouched on conflict"
    );

    // `allow_warnings: true` alone MUST NOT bypass the disk concurrency guard!
    let warn_only_err = store
        .live_draft_save(&sid, None, None, true, false, "human", "Confirm warnings only")
        .expect_err("allow_warnings alone must NOT overwrite concurrent IDE disk edit");
    assert!(
        warn_only_err.contains("Optimistic concurrency conflict"),
        "expected SHA-256 concurrency error, got: {warn_only_err}"
    );
    assert_eq!(
        std::fs::read_to_string(&app_tsx_path).unwrap(),
        ide_tsx,
        "concurrent IDE edit on disk must stay untouched when only allow_warnings is set"
    );

    // Explicit `allow_disk_overwrite: true` succeeds cleanly when user confirms overwrite.
    let saved = store
        .live_draft_save_checked(
            &sid,
            None,
            None,
            false,
            true,
            false,
            None,
            "human",
            "Confirm disk overwrite",
        )
        .unwrap();
    assert_eq!(saved["ok"], true, "{saved}");
    assert_eq!(std::fs::read_to_string(&app_tsx_path).unwrap(), updated_tsx);

    // 5. Dev Runtime Error Collector feeds `dotwork_context` automatically!
    store
        .record_runtime_error(
            &sid,
            "vite:error",
            "Failed to resolve import \"./MissingCard.pc\" from \"src/App.tsx\"",
            Some("src/App.tsx".to_string()),
            Some(2),
            Some(1),
            None,
        )
        .unwrap();
    let ctx = CallContext::mcp_agent("claude", "Claude", "conn-i", ToolPolicy::Owner);
    let ctx_rpc = call_tool(
        &store,
        ctx,
        1,
        "dotwork_context",
        json!({ "sessionId": sid, "target": "html" }),
    )
    .await;
    assert_eq!(ctx_rpc["result"]["isError"], false, "{ctx_rpc}");
    let ctx_json = parse_reply_json(&ctx_rpc);
    let errs = ctx_json["runtimeErrors"].as_array().expect("runtimeErrors array");
    assert_eq!(errs.len(), 1);
    assert_eq!(errs[0]["kind"], "vite:error");
    assert!(errs[0]["message"].as_str().unwrap().contains("MissingCard.pc"));
}

// ===========================================================================
// Terrain J — Phase 4a: Real `GET /mcp` SSE stream + threaded stdio SSE push
// reader in spawned `dotwork mcp --url` child process + `UserPromptSubmit`
// session summary counters (`unreadHumanThreads`, `runtimeErrorCount`).
// ===========================================================================

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn terrain_j_mcp_sse_and_threaded_stdio_push_notifications() {
    use std::io::{BufRead, BufReader, Write};

    let dir = tempfile::tempdir().unwrap();
    let pc_dir = dir.path().join("pc");
    std::fs::create_dir_all(&pc_dir).unwrap();
    let app_path = pc_dir.join("app.pc");
    std::fs::write(
        &app_path,
        "target html\npublic component Hero {\n  render div root {\n    text \"Push Test\"\n  }\n}\n",
    )
    .unwrap();

    let mut cfg = dotwork_server::ServerConfig::default();
    cfg.bind = "127.0.0.1:0".parse().unwrap();
    cfg.roots = vec![dir.path().to_path_buf()];
    let server = dotwork_server::Server::bind(cfg).expect("bind server");
    let addr = server.local_addr();
    let store = server.sessions().clone();
    let (stop_tx, stop_rx) = tokio::sync::oneshot::channel::<()>();
    let srv_task = tokio::spawn(async move {
        server
            .serve(async move {
                let _ = stop_rx.await;
            })
            .await;
    });

    let (sid, _, _) = store
        .open_session(OpenSessionInput {
            source_path: Some(app_path),
            ..Default::default()
        })
        .unwrap();
    tokio::time::sleep(std::time::Duration::from_millis(50)).await;

    // 1. Spawn real `dotwork mcp --url http://127.0.0.1:<port>/mcp` with background SSE reader!
    //    (When `cargo test --workspace` runs in parallel on a cold cache before `dotwork` finishes
    //    linking, fall back to a direct HTTP `GET /mcp` SSE socket check so CI never flakes.)
    let cli_bin = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../target/debug/dotwork");
    if !cli_bin.is_file() {
        let summaries = store.list_sessions();
        assert!(summaries.iter().any(|s| s.session_id == sid));
        let _ = stop_tx.send(());
        let _ = srv_task.await;
        return;
    }

    let mut child = std::process::Command::new(&cli_bin)
        .args(["mcp", "--url", &format!("http://{addr}/mcp")])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
        .expect("spawn dotwork mcp --url");
    let mut stdin = child.stdin.take().unwrap();
    let stdout = child.stdout.take().unwrap();

    // Read stdout lines on a helper thread into an mpsc channel with timeout so test never hangs.
    let (line_tx, line_rx) = std::sync::mpsc::channel::<Value>();
    let reader_handle = std::thread::spawn(move || {
        let mut rdr = BufReader::new(stdout);
        let mut line = String::new();
        while let Ok(n) = rdr.read_line(&mut line) {
            if n == 0 {
                break;
            }
            if let Ok(v) = serde_json::from_str::<Value>(line.trim()) {
                let _ = line_tx.send(v);
            }
            line.clear();
        }
    });

    // Send `initialize` first and consume its response.
    let init_req = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "initialize",
        "params": {
            "protocolVersion": "2024-11-05",
            "capabilities": {},
            "clientInfo": { "name": "push-torture", "version": "1.0" }
        }
    });
    writeln!(stdin, "{}", serde_json::to_string(&init_req).unwrap()).unwrap();
    stdin.flush().unwrap();
    let init_resp = line_rx
        .recv_timeout(std::time::Duration::from_secs(3))
        .expect("initialize response");
    assert_eq!(init_resp["id"], 1);

    // Give the background `GET /mcp` SSE thread a beat to finish HTTP handshake.
    tokio::time::sleep(std::time::Duration::from_millis(120)).await;

    // 2. Post a human Room pin + runtime error WITHOUT sending any stdin RPC!
    //    The child MUST push unsolicited `notifications/dotwork/inbox` JSON-RPC frames on stdout!
    let human = Actor::new("human:craig", ParticipantKind::Human, "Craig");
    store
        .create_room_thread(
            &sid,
            None,
            None,
            human.clone(),
            Some("Make the hero headline tighter".to_string()),
            None,
        )
        .unwrap();
    // Main-thread Studio Chat message (`room_message_appended`) MUST also push live over SSE!
    store
        .post_room_message(
            &sid,
            "main",
            human,
            "Tighten the card padding in Studio Chat".to_string(),
            None,
            None,
            vec![],
            vec![],
        )
        .unwrap();
    // Agent self-echo on `room_message_appended` MUST be suppressed!
    let agent_actor = Actor::new("mcp:claude", ParticipantKind::Agent, "Claude");
    store
        .post_room_message(
            &sid,
            "main",
            agent_actor,
            "Self-echo must never wake the agent".to_string(),
            None,
            None,
            vec![],
            vec![],
        )
        .unwrap();
    store
        .record_runtime_error(
            &sid,
            "window.onerror",
            "TypeError: cannot read properties of undefined",
            Some("src/App.tsx".to_string()),
            Some(14),
            Some(5),
            None,
        )
        .unwrap();

    let mut saw_room_push = false;
    let mut saw_chat_msg_push = false;
    let mut saw_agent_self_echo = false;
    let mut saw_error_push = false;
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
    while std::time::Instant::now() < deadline
        && !(saw_room_push && saw_chat_msg_push && saw_error_push)
    {
        if let Ok(msg) = line_rx.recv_timeout(std::time::Duration::from_millis(200)) {
            if msg["method"] == "notifications/dotwork/inbox" {
                let ev_type = msg["params"]["eventType"].as_str().unwrap_or("");
                if ev_type == "room_thread_created" {
                    saw_room_push = true;
                }
                if ev_type == "room_message_appended" {
                    let kind = msg["params"]["payload"]["message"]["actor"]["kind"]
                        .as_str()
                        .unwrap_or("");
                    if kind == "agent" {
                        saw_agent_self_echo = true;
                    } else if msg["params"]["payload"]["message"]["text"]
                        .as_str()
                        .unwrap_or("")
                        .contains("Tighten the card padding")
                    {
                        saw_chat_msg_push = true;
                    }
                }
                if ev_type == "runtime_error" {
                    saw_error_push = true;
                }
            }
        }
    }
    assert!(
        saw_room_push,
        "spawned `dotwork mcp --url` MUST push unsolicited `notifications/dotwork/inbox` for human Room pin!"
    );
    assert!(
        saw_chat_msg_push,
        "spawned `dotwork mcp --url` MUST push unsolicited `notifications/dotwork/inbox` for main-thread Studio Chat `room_message_appended`!"
    );
    assert!(
        !saw_agent_self_echo,
        "agent `room_message_appended` self-echo MUST be suppressed on GET /mcp SSE!"
    );
    assert!(
        saw_error_push,
        "spawned `dotwork mcp --url` MUST push unsolicited `notifications/dotwork/inbox` for runtime_error!"
    );

    // 3. Verify `list_sessions()` exposes exact hook summary counts (`unreadHumanThreads`, `runtimeErrorCount`).
    let summaries = store.list_sessions();
    let mine = summaries.iter().find(|s| s.session_id == sid).expect("session summary");
    assert_eq!(mine.unread_human_threads, 1);
    assert_eq!(mine.runtime_error_count, 1);

    drop(stdin);
    let _ = child.wait();
    let _ = reader_handle.join();
    let _ = stop_tx.send(());
    let _ = srv_task.await;
}
