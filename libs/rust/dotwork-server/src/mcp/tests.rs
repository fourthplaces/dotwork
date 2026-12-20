use super::*;

mod window_pairing_tests {
    use super::*;
    use crate::channel::{FeedTopic, HelloProfile, HelloRequest, Principal};
    use std::collections::BTreeMap;

    #[tokio::test]
    async fn two_mcp_sessions_sharing_workspace_get_distinct_window_ids_and_never_cross_streams() {
        let store = SessionStore::new(
            crate::designer::LlmDesignerProvider::from_env(),
            crate::vision::AutoVisionProvider::from_env(),
            false,
        );
        store.set_http_base("http://127.0.0.1:8651".to_string());

        let open_body = json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "tools/call",
            "params": { "name": "session_open", "arguments": { "title": "Shared Board" } }
        });

        // Chat A opens workspace
        let reply_a = handle_rpc_with_proxy_and_window(
            store.clone(),
            Some("Antigravity A"),
            Some("mcp-sess-alpha"),
            None,
            None,
            open_body,
        )
        .await;
        let text_a = reply_a["result"]["content"][0]["text"].as_str().unwrap();
        let data_a: Value = serde_json::from_str(text_a).unwrap();
        let ws_id = data_a["sessionId"].as_str().unwrap().to_string();
        let win_a = data_a["windowId"].as_str().unwrap().to_string();
        assert!(data_a["studioUrl"].as_str().unwrap().contains(&format!("window={win_a}")));

        // Chat B opens the SAME workspace (`sessionId: ws_id`) with its own `Mcp-Session-Id`
        let open_b = json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": "tools/call",
            "params": { "name": "session_open", "arguments": { "sessionId": ws_id } }
        });
        let reply_b = handle_rpc_with_proxy_and_window(
            store.clone(),
            Some("Antigravity B"),
            Some("mcp-sess-beta"),
            None,
            None,
            open_b,
        )
        .await;
        let text_b = reply_b["result"]["content"][0]["text"].as_str().unwrap();
        let data_b: Value = serde_json::from_str(text_b).unwrap();
        let win_b = data_b["windowId"].as_str().unwrap().to_string();
        assert_ne!(win_a, win_b);
        assert!(data_b["studioUrl"].as_str().unwrap().contains(&format!("window={win_b}")));

        // Join two Studio UI windows using their respective `?window=` keys
        let ui_a = store
            .join_channel(
                &ws_id,
                Principal::local_owner("p:local-owner"),
                &HelloRequest {
                    protocol_version: 1,
                    workspace_id: ws_id.clone(),
                    resume_token: None,
                    profile: HelloProfile {
                        name: "Studio A".into(),
                        capabilities: vec!["ui".into()],
                        window_id: Some(win_a.clone()),
                        window_bound: true,
                        ..Default::default()
                    },
                    topics: vec![FeedTopic::Presence],
                    cursors: BTreeMap::new(),
                    stateless: false,
                },
            )
            .expect("join ui A");
        let ui_b = store
            .join_channel(
                &ws_id,
                Principal::local_owner("p:local-owner"),
                &HelloRequest {
                    protocol_version: 1,
                    workspace_id: ws_id.clone(),
                    resume_token: None,
                    profile: HelloProfile {
                        name: "Studio B".into(),
                        capabilities: vec!["ui".into()],
                        window_id: Some(win_b.clone()),
                        window_bound: true,
                        ..Default::default()
                    },
                    topics: vec![FeedTopic::Presence],
                    cursors: BTreeMap::new(),
                    stateless: false,
                },
            )
            .expect("join ui B");

        // Chat A calls `session_select(focusUser: true)` -> steers strictly Studio A (even though Studio B joined later!)
        let sel_a = handle_rpc_with_proxy_and_window(
            store.clone(),
            Some("Antigravity A"),
            Some("mcp-sess-alpha"),
            None,
            None,
            json!({
                "jsonrpc": "2.0",
                "id": 3,
                "method": "tools/call",
                "params": {
                    "name": "session_select",
                    "arguments": { "sessionId": ws_id, "targetId": "Hero", "focusUser": true }
                }
            }),
        )
        .await;
        let sel_a_data: Value =
            serde_json::from_str(sel_a["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
        assert_eq!(sel_a_data["intent"], "show");
        assert_eq!(sel_a_data["targetSessionId"], ui_a.session_id);
        assert_eq!(sel_a_data["windowId"], win_a);
        assert!(sel_a_data["focusUrl"].as_str().unwrap().contains(&format!("window={win_a}")));

        // Chat B calls `session_point(intent: "show")` -> steers strictly Studio B
        let pt_b = handle_rpc_with_proxy_and_window(
            store.clone(),
            Some("Antigravity B"),
            Some("mcp-sess-beta"),
            None,
            None,
            json!({
                "jsonrpc": "2.0",
                "id": 4,
                "method": "tools/call",
                "params": {
                    "name": "session_point",
                    "arguments": {
                        "sessionId": ws_id,
                        "intent": "show",
                        "stops": [{ "target": { "kind": "node", "id": "Footer" } }]
                    }
                }
            }),
        )
        .await;
        let pt_b_data: Value =
            serde_json::from_str(pt_b["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
        assert_eq!(pt_b_data["intent"], "show");
        assert_eq!(pt_b_data["targetSessionId"], ui_b.session_id);
        assert_eq!(pt_b_data["windowId"], win_b);
    }

    #[tokio::test]
    async fn playground_mcp_bridge_takes_overlap_impact_and_apply() {
        let store = SessionStore::new(
            crate::designer::LlmDesignerProvider::from_env(),
            crate::vision::AutoVisionProvider::from_env(),
            false,
        );
        let (sid, _, _) = store
            .open_session(crate::sessions::OpenSessionInput {
                title: Some("MCP Playground".into()),
                session_id: Some("mcp-play".into()),
                ..Default::default()
            })
            .unwrap();

        let call = |id: u64, name: &str, arguments: Value| {
            let s = store.clone();
            let name_owned = name.to_string();
            let req = json!({
                "jsonrpc": "2.0",
                "id": id,
                "method": "tools/call",
                "params": { "name": name, "arguments": arguments }
            });
            async move {
                let res = handle_rpc_with_proxy_and_window(
                    s,
                    Some("Codex"),
                    Some("mcp-codex-1"),
                    None,
                    None,
                    req,
                )
                .await;
                let txt = res["result"]["content"][0]["text"]
                    .as_str()
                    .unwrap_or_else(|| panic!("unexpected MCP reply for {name_owned}: {res}"));
                serde_json::from_str::<Value>(txt).unwrap()
            }
        };

        // 1. Seed initial graph via standard dotwork_workspace_tx
        let seed = call(
            1,
            "dotwork_workspace_tx",
            json!({
                "sessionId": sid,
                "label": "Seed",
                "ops": [
                    { "op": "put_text", "path": "pc/btn.pc", "content": "target html\npublic component Btn { render button b { text \"Go\" } }\n" },
                    { "op": "put_text", "path": "pc/hero.pc", "content": "target html\nimport \"./btn.pc\" as bt\npublic component Hero { render section h { bt.Btn cta() } }\n" },
                    { "op": "put_text", "path": "pc/footer.pc", "content": "target html\npublic component Footer { render footer f { text \"©\" } }\n" }
                ]
            }),
        )
        .await;
        assert_eq!(seed["ok"], true);

        // 2. Two parallel agents fork isolated Takes & commit without mutating `main`!
        assert_eq!(
            call(2, "dotwork_take_create", json!({ "sessionId": sid, "refName": "ai/btn" })).await["ok"],
            true
        );
        assert_eq!(
            call(3, "dotwork_take_create", json!({ "sessionId": sid, "refName": "ai/footer" })).await["ok"],
            true
        );
        let c_btn = call(
            4,
            "dotwork_take_commit",
            json!({
                "sessionId": sid,
                "refName": "ai/btn",
                "label": "Update Btn",
                "ops": [{ "op": "put_text", "path": "pc/btn.pc", "content": "target html\npublic component Btn { render button b { text \"Buy Now\" } }\n" }]
            }),
        )
        .await;
        let btn_bid = c_btn["commit"]["beatId"].as_str().unwrap().to_string();

        let c_foot = call(
            5,
            "dotwork_take_commit",
            json!({
                "sessionId": sid,
                "refName": "ai/footer",
                "label": "Update Footer",
                "ops": [{ "op": "put_text", "path": "pc/footer.pc", "content": "target html\npublic component Footer { render footer f { text \"© 2026\" } }\n" }]
            }),
        )
        .await;
        let foot_bid = c_foot["commit"]["beatId"].as_str().unwrap().to_string();

        // 3. $0 Overlap radar confirms `ai/btn` and `ai/footer` are strictly disjoint!
        let ov = call(
            6,
            "dotwork_take_overlap",
            json!({ "sessionId": sid, "refA": "ai/btn", "refB": "ai/footer" }),
        )
        .await;
        assert_eq!(ov["overlap"]["disjoint"], true);

        // 4. Opt-in `dotwork_inspect_impact` surfaces transitive Hero consumer on `ai/btn`!
        let impact = call(
            7,
            "dotwork_inspect_impact",
            json!({
                "sessionId": sid,
                "picks": [{ "beatId": btn_bid, "scope": { "kind": "view", "path": "btn.pc", "includeDependencies": false } }],
                "requestedScope": { "kind": "instanceOnly", "file": "hero.pc", "componentName": "Hero" },
                "includeGallery": true
            }),
        )
        .await;
        assert_eq!(impact["prepared"]["gateVerdict"]["status"], "requireReview");
        assert_eq!(impact["prepared"]["impactGallery"].as_array().unwrap().len(), 2);

        // 5. Land BOTH Takes onto `main` in 1 atomic beat via `dotwork_history_apply`!
        let applied = call(
            8,
            "dotwork_history_apply",
            json!({
                "sessionId": sid,
                "label": "Land Btn + Footer Takes",
                "picks": [
                    { "beatId": btn_bid, "scope": { "kind": "view", "path": "btn.pc", "includeDependencies": false } },
                    { "beatId": foot_bid, "scope": { "kind": "view", "path": "footer.pc", "includeDependencies": false } }
                ]
            }),
        )
        .await;
        assert_eq!(applied["ok"], true);
        let beats = call(9, "dotwork_history_beats", json!({ "sessionId": sid })).await;
        assert_eq!(beats["dag"]["refs"]["main"].as_str(), applied["applied"]["outcome"]["beatId"].as_str());
    }
}

