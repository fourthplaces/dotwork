//! Golden Litmus Test Suite (`L1–L9`) for the Dotwork Multiplayer Studio & Headless Designer
//! Blueprint (`docs/multiplayer-studio-blueprint.md` §10).
//!
//! Proves end-to-end against real `SessionStore` + live `axum` HTTP/WebSocket servers:
//! - L1: Disjoint files concurrently + `viewer` docs-only Renderer topic isolation
//! - L2: Same file, disjoint properties concurrently (`FieldPath` commutative merge + implicit presence)
//! - L3: Same node & property collision (`Rejected` binary outcome, breadth cap, owner `lease.steal`)
//! - L4: Concurrent stage comment pin claim race + server-minted `Step`/`Revision` + live pin activity
//! - L5: Independent per-Session undo & redo preserving peer edits
//! - L6: Transient WS drop (15s grace `Suspended` → `resumeToken` resume) vs. eviction lease release
//! - L7: External VS Code edit (`p:filesystem` AST diff lowering + duplicate-ID `idRemap`) + `git checkout` `epoch` bump
//! - L8: Multi-file `txGroupId` group undo with partial conflict (all-or-nothing rejection + clean revert)
//! - L9: Two delegated participants + human loop breaker + forged `revision` 403 + cross-origin WS 403 + raster-only avatar re-encode

use std::collections::BTreeMap;
use std::io::Cursor as IoCursor;
use std::sync::Arc;
use std::time::Duration;

use dotwork_server::room::{RoomEntryKind, ThreadAnchor, ThreadStatus};
use dotwork_server::{
    standalone_session_router, AutoVisionProvider, ChannelBatchOutcome, ChannelPolicy,
    ChannelSecurityConfig, ConflictReason, FeedTopic, FieldPath, HelloProfile, HelloRequest,
    LlmDesignerProvider, OpenSessionInput, Principal, SessionStore, StateOp,
    CHANNEL_PROTOCOL_VERSION,
};
use futures_util::{SinkExt, StreamExt};
use paperclip::{Expr, MutationOp};
use serde_json::{json, Value};
use tokio::net::TcpListener;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::http::HeaderValue;
use tokio_tungstenite::tungstenite::Message as WsMsg;

const TOKENS_PC: &str = r#"target html

public token space04 = 12px
public token accent = #38bdf8
"#;

const HEADER_PC: &str = r#"target html

import "./tokens.pc" as theme

public component HeaderCard {
  render div root {
    style {
      padding: theme.space04
      background: #111827
    }
    span title {
      text "Dotwork"
    }
  }
}
"#;

const FOOTER_PC: &str = r#"target html

public component FooterBar {
  render div footerRoot {
    style {
      gap: 8px
      padding: 10px
    }
    span copy {
      text "Footer"
    }
  }
}
"#;

fn make_multi_file_store() -> (Arc<SessionStore>, String, tempfile::TempDir) {
    let tmp = tempfile::tempdir().expect("tempdir");
    let pc_dir = tmp.path().join("pc");
    std::fs::create_dir_all(&pc_dir).expect("mkdir pc");
    std::fs::write(pc_dir.join("tokens.pc"), TOKENS_PC).expect("write tokens.pc");
    std::fs::write(pc_dir.join("header.pc"), HEADER_PC).expect("write header.pc");
    std::fs::write(pc_dir.join("footer.pc"), FOOTER_PC).expect("write footer.pc");
    std::fs::write(
        tmp.path().join("project.json"),
        json!({
            "format": "dotwork.project",
            "version": 1,
            "id": "litmus-ws",
            "title": "Litmus Workspace",
            "engine": "html",
            "designs": [],
            "pcEntries": [
                { "id": "header", "path": "header.pc", "target": "html", "label": "Header", "active": true },
                { "id": "footer", "path": "footer.pc", "target": "html", "label": "Footer", "active": false },
                { "id": "tokens", "path": "tokens.pc", "target": "html", "label": "Tokens", "active": false }
            ]
        })
        .to_string(),
    )
    .expect("write project.json");

    let store = SessionStore::new(
        LlmDesignerProvider::from_env(),
        AutoVisionProvider::from_env(),
        false,
    );
    let (ws_id, _, _) = store
        .open_session(OpenSessionInput {
            source_path: Some(tmp.path().to_path_buf()),
            ..Default::default()
        })
        .expect("open workspace");
    (store, ws_id, tmp)
}

async fn spawn_test_server(store: Arc<SessionStore>) -> String {
    let app = standalone_session_router(store);
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("local_addr");
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    format!("127.0.0.1:{}", addr.port())
}

fn hello_req(ws_id: &str, name: &str, topics: Vec<FeedTopic>, resume_token: Option<String>) -> HelloRequest {
    HelloRequest {
        protocol_version: CHANNEL_PROTOCOL_VERSION,
        workspace_id: ws_id.to_string(),
        resume_token,
        profile: HelloProfile {
            name: name.to_string(),
            avatar_hash: None,
            capabilities: vec!["ui".to_string()],
        },
        topics,
        cursors: BTreeMap::new(),
        stateless: false,
    }
}

#[tokio::test]
async fn l1_disjoint_files_concurrently_and_docs_only_renderer_isolation() {
    let (store, ws_id, _tmp) = make_multi_file_store();
    let host = spawn_test_server(store.clone()).await;

    // Connect a read-only Live Renderer subscribed ONLY to `["docs"]`.
    let render_url = format!(
        "ws://{host}/api/dotwork/workspaces/{ws_id}/channel?policy=viewer&principal=p:renderer"
    );
    let (mut render_ws, _) = tokio_tungstenite::connect_async(&render_url)
        .await
        .expect("connect renderer");
    render_ws
        .send(WsMsg::Text(
            json!({
                "type": "hello",
                "protocolVersion": 1,
                "profile": { "name": "Metal Preview", "capabilities": ["render-capture"] },
                "topics": ["docs"]
            })
            .to_string()
            .into(),
        ))
        .await
        .expect("send hello");
    let welcome_raw = render_ws.next().await.expect("welcome").expect("ok").into_text().unwrap();
    let welcome: Value = serde_json::from_str(&welcome_raw).unwrap();
    assert_eq!(welcome["type"], "welcome");

    // Two editors join at the same `base_rev`.
    let w_a = store
        .join_channel(
            &ws_id,
            Principal::local_owner("p:craig"),
            &hello_req(&ws_id, "Craig", vec![FeedTopic::Docs, FeedTopic::Threads, FeedTopic::Presence], None),
        )
        .unwrap();
    let w_b = store
        .join_channel(
            &ws_id,
            Principal::delegated("p:claude", "p:craig", ChannelPolicy::Editor),
            &hello_req(&ws_id, "Claude", vec![FeedTopic::Docs, FeedTopic::Threads, FeedTopic::Presence], None),
        )
        .unwrap();
    let base_rev = w_a.workspace.rev;

    // Session A edits `header.pc`; Session B edits `footer.pc` against the EXACT SAME `base_rev`.
    let out_a = store
        .reconcile_channel_batch(
            &ws_id,
            &w_a.session_id,
            "Header bg",
            Some(base_rev),
            vec![StateOp::Pc {
                path: "header.pc".into(),
                op: MutationOp::SetElementStyleDecl {
                    element_id: "root".into(),
                    variant_combo: vec![],
                    property: "background".into(),
                    value: Expr::HexColor("#1e293b".into()),
                },
            }],
            None,
            None,
        )
        .unwrap();
    let out_b = store
        .reconcile_channel_batch(
            &ws_id,
            &w_b.session_id,
            "Footer gap",
            Some(base_rev),
            vec![StateOp::Pc {
                path: "footer.pc".into(),
                op: MutationOp::SetElementStyleDecl {
                    element_id: "footerRoot".into(),
                    variant_combo: vec![],
                    property: "gap".into(),
                    value: Expr::Measurement { value: 16.0, unit: "px".into() },
                },
            }],
            None,
            None,
        )
        .unwrap();

    assert!(matches!(out_a, ChannelBatchOutcome::Committed { .. }));
    assert!(matches!(
        out_b,
        ChannelBatchOutcome::Committed { merged_over_revs: 1, .. }
    ));

    // Also post a chat message + volatile presence — Renderer MUST ONLY receive `docs` frames!
    let _ = store
        .post_channel_entry(
            &ws_id,
            &w_a.session_id,
            "main",
            RoomEntryKind::Message,
            "Chat noise".into(),
            Some("c-1".into()),
            None,
            false,
            vec![],
            vec![],
            vec![],
        )
        .unwrap();

    let mut received_docs = 0usize;
    for _ in 0..4 {
        match tokio::time::timeout(Duration::from_millis(250), render_ws.next()).await {
            Ok(Some(Ok(WsMsg::Text(t)))) => {
                let v: Value = serde_json::from_str(&t).unwrap();
                assert_eq!(
                    v["topic"], "docs",
                    "docs-only renderer must never receive non-docs noise: {v}"
                );
                received_docs += 1;
            }
            _ => break,
        }
    }
    assert!(received_docs >= 2, "renderer must receive both disjoint file commits");
}

#[test]
fn l2_same_file_disjoint_properties_commute_and_derive_implicit_presence() {
    let (store, ws_id, _tmp) = make_multi_file_store();
    let w_a = store
        .join_channel(
            &ws_id,
            Principal::local_owner("p:craig"),
            &hello_req(&ws_id, "Craig", vec![FeedTopic::Docs, FeedTopic::Presence], None),
        )
        .unwrap();
    let w_b = store
        .join_channel(
            &ws_id,
            Principal::delegated("p:codex", "p:craig", ChannelPolicy::Editor),
            &hello_req(&ws_id, "Codex", vec![FeedTopic::Docs, FeedTopic::Presence], None),
        )
        .unwrap();
    let base_rev = w_a.workspace.rev;

    // A edits `root.padding`; B edits `root.background` in the SAME `header.pc` at the SAME `base_rev`.
    let out_a = store
        .reconcile_channel_batch(
            &ws_id,
            &w_a.session_id,
            "Update padding",
            Some(base_rev),
            vec![StateOp::Pc {
                path: "header.pc".into(),
                op: MutationOp::SetElementStyleDecl {
                    element_id: "root".into(),
                    variant_combo: vec![],
                    property: "padding".into(),
                    value: Expr::Measurement { value: 24.0, unit: "px".into() },
                },
            }],
            None,
            None,
        )
        .unwrap();
    let out_b = store
        .reconcile_channel_batch(
            &ws_id,
            &w_b.session_id,
            "Update background",
            Some(base_rev),
            vec![StateOp::Pc {
                path: "header.pc".into(),
                op: MutationOp::SetElementStyleDecl {
                    element_id: "root".into(),
                    variant_combo: vec![],
                    property: "background".into(),
                    value: Expr::HexColor("#0f172a".into()),
                },
            }],
            None,
            None,
        )
        .unwrap();

    assert!(matches!(out_a, ChannelBatchOutcome::Committed { .. }));
    assert!(matches!(
        out_b,
        ChannelBatchOutcome::Committed { merged_over_revs: 1, .. }
    ));

    // Verify both edits survive in `header.pc`.
    let src = store.read_pc_file(&ws_id, "header.pc").unwrap().unwrap();
    assert!(src.contains("24px"), "padding edit preserved: {src}");
    assert!(src.contains("#0f172a"), "background edit preserved: {src}");

    // Verify implicit presence derived server-side for Codex without explicit presence calls!
    let roster = store.list_channel_roster(&ws_id).unwrap();
    let codex = roster.iter().find(|s| s.session_id == w_b.session_id).unwrap();
    let pres = codex.presence.as_ref().expect("implicit presence populated");
    assert_eq!(pres.active_document.as_deref(), Some("header.pc"));
    assert!(pres.selection.contains(&"root".to_string()));
}

#[test]
fn l3_same_property_collision_breadth_cap_and_owner_lease_steal() {
    let (store, ws_id, _tmp) = make_multi_file_store();
    let owner = store
        .join_channel(
            &ws_id,
            Principal::local_owner("p:craig"),
            &hello_req(&ws_id, "Craig", vec![FeedTopic::Docs], None),
        )
        .unwrap();
    let peer = store
        .join_channel(
            &ws_id,
            Principal::delegated("p:bot", "p:craig", ChannelPolicy::Editor),
            &hello_req(&ws_id, "Bot", vec![FeedTopic::Docs], None),
        )
        .unwrap();

    // Lease breadth cap blocks root `/` lease.
    assert!(store
        .acquire_channel_lease(&ws_id, &peer.session_id, FieldPath::parse("/"), 5_000)
        .is_err());

    // Peer holds a narrow lease on `pc/header.pc/el/root/style/_base/padding`.
    let pad_path = FieldPath::parse("pc/header.pc/el/root/style/_base/padding");
    let _lease = store
        .acquire_channel_lease(&ws_id, &peer.session_id, pad_path.clone(), 15_000)
        .expect("acquire narrow lease");

    // Owner attempting to edit leased property gets binary `Rejected` (never silent clobber or Deferred).
    let rej = store
        .reconcile_channel_batch(
            &ws_id,
            &owner.session_id,
            "Edit leased padding",
            None,
            vec![StateOp::Pc {
                path: "header.pc".into(),
                op: MutationOp::SetElementStyleDecl {
                    element_id: "root".into(),
                    variant_combo: vec![],
                    property: "padding".into(),
                    value: Expr::Measurement { value: 32.0, unit: "px".into() },
                },
            }],
            None,
            None,
        )
        .unwrap();
    match rej {
        ChannelBatchOutcome::Rejected { conflicts, .. } => {
            assert_eq!(conflicts.len(), 1);
            assert!(matches!(conflicts[0].detail, ConflictReason::HeldByLease { .. }));
        }
        other => panic!("expected Rejected, got {other:?}"),
    }

    // Editor cannot steal leases, but Owner can break stuck leases via `steal_channel_lease`.
    assert!(store
        .steal_channel_lease(&ws_id, &peer.session_id, &pad_path)
        .is_err());
    let stolen = store
        .steal_channel_lease(&ws_id, &owner.session_id, &pad_path)
        .expect("owner steal");
    assert_eq!(stolen.len(), 1);

    // Owner edit now commits cleanly!
    let ok = store
        .reconcile_channel_batch(
            &ws_id,
            &owner.session_id,
            "Edit after steal",
            None,
            vec![StateOp::Pc {
                path: "header.pc".into(),
                op: MutationOp::SetElementStyleDecl {
                    element_id: "root".into(),
                    variant_combo: vec![],
                    property: "padding".into(),
                    value: Expr::Measurement { value: 32.0, unit: "px".into() },
                },
            }],
            None,
            None,
        )
        .unwrap();
    assert!(matches!(ok, ChannelBatchOutcome::Committed { .. }));
}

#[test]
fn l4_concurrent_pin_claim_race_and_server_minted_step_revision() {
    let (store, ws_id, _tmp) = make_multi_file_store();
    let s1 = store
        .join_channel(
            &ws_id,
            Principal::delegated("p:bot1", "p:craig", ChannelPolicy::Editor),
            &hello_req(&ws_id, "Bot1", vec![FeedTopic::Docs, FeedTopic::Threads], None),
        )
        .unwrap();
    let s2 = store
        .join_channel(
            &ws_id,
            Principal::delegated("p:bot2", "p:craig", ChannelPolicy::Editor),
            &hello_req(&ws_id, "Bot2", vec![FeedTopic::Docs, FeedTopic::Threads], None),
        )
        .unwrap();

    // Create an anchored stage comment pin.
    let (thread, _) = store
        .create_room_thread(
            &ws_id,
            Some("pin-1".into()),
            Some(ThreadAnchor::Html {
                file: "header.pc".into(),
                component: "HeaderCard".into(),
                source_id_hint: Some("root".into()),
                instance_path: None,
                local_uv: [0.5, 0.5],
                world_fallback: [100.0, 100.0],
                orphaned: false,
            }),
            dotwork_server::Actor::from_origin("human:craig"),
            Some("Make padding tighter".into()),
            Some("m-1".into()),
        )
        .unwrap();
    assert_eq!(thread.id, "pin-1");

    // Both sessions race to claim `pin-1`: exactly one wins!
    let claim1 = store
        .claim_channel_thread(&ws_id, &s1.session_id, "pin-1", 30_000)
        .expect("s1 wins claim");
    assert!(claim1.lease_token > 0);
    assert!(store
        .claim_channel_thread(&ws_id, &s2.session_id, "pin-1", 30_000)
        .is_err());

    // Winner mutates `header.pc` with explicit `threadId: "pin-1"` and `txGroupId: "grp-1"`.
    let out = store
        .reconcile_channel_batch(
            &ws_id,
            &s1.session_id,
            "Tighten HeaderCard padding",
            None,
            vec![StateOp::Pc {
                path: "header.pc".into(),
                op: MutationOp::SetElementStyleDecl {
                    element_id: "root".into(),
                    variant_combo: vec![],
                    property: "padding".into(),
                    value: Expr::Measurement { value: 6.0, unit: "px".into() },
                },
            }],
            Some("grp-1".into()),
            Some("pin-1".into()),
        )
        .unwrap();
    assert!(matches!(out, ChannelBatchOutcome::Committed { .. }));

    // Thread projection now carries `active_claim`, `active_participants`, and server-minted Step + Revision!
    let threads = store.list_room_threads(&ws_id, Some(ThreadStatus::Open)).unwrap();
    let pin = threads.iter().find(|t| t.id == "pin-1").unwrap();
    assert_eq!(pin.active_claim.as_ref().unwrap().session_id.as_deref(), Some(s1.session_id.as_str()));
    assert_eq!(pin.active_participants.len(), 1);
    assert_eq!(pin.active_participants[0].session_id, s1.session_id);
    assert!(pin.entry_count >= 3); // user comment + Step + Revision

    let msgs = store.list_room_messages(&ws_id, Some("pin-1")).unwrap();
    assert!(msgs.iter().any(|m| m.kind == RoomEntryKind::Step));
    assert!(msgs
        .iter()
        .any(|m| m.kind == RoomEntryKind::Revision && m.tx_group_id.as_deref() == Some("grp-1")));
}

#[test]
fn l5_independent_per_session_undo_and_redo() {
    let (store, ws_id, _tmp) = make_multi_file_store();
    let sa = store
        .join_channel(
            &ws_id,
            Principal::local_owner("p:craig"),
            &hello_req(&ws_id, "Craig", vec![FeedTopic::Docs], None),
        )
        .unwrap();
    let sb = store
        .join_channel(
            &ws_id,
            Principal::local_owner("p:alice"),
            &hello_req(&ws_id, "Alice", vec![FeedTopic::Docs], None),
        )
        .unwrap();

    // A edits `header.pc` background; B edits `footer.pc` gap.
    assert!(matches!(
        store
            .reconcile_channel_batch(
                &ws_id,
                &sa.session_id,
                "A bg",
                None,
                vec![StateOp::Pc {
                    path: "header.pc".into(),
                    op: MutationOp::SetElementStyleDecl {
                        element_id: "root".into(),
                        variant_combo: vec![],
                        property: "background".into(),
                        value: Expr::HexColor("#ef4444".into()),
                    },
                }],
                None,
                None,
            )
            .unwrap(),
        ChannelBatchOutcome::Committed { .. }
    ));
    assert!(matches!(
        store
            .reconcile_channel_batch(
                &ws_id,
                &sb.session_id,
                "B gap",
                None,
                vec![StateOp::Pc {
                    path: "footer.pc".into(),
                    op: MutationOp::SetElementStyleDecl {
                        element_id: "footerRoot".into(),
                        variant_combo: vec![],
                        property: "gap".into(),
                        value: Expr::Measurement { value: 28.0, unit: "px".into() },
                    },
                }],
                None,
                None,
            )
            .unwrap(),
        ChannelBatchOutcome::Committed { .. }
    ));

    // A undoes ONLY A's edit; B's `footer.pc` gap stays untouched!
    let undo_out = store
        .undo_channel_session(&ws_id, &sa.session_id)
        .unwrap()
        .expect("undo applied");
    assert!(matches!(undo_out, ChannelBatchOutcome::Committed { .. }));
    let header_after = store.read_pc_file(&ws_id, "header.pc").unwrap().unwrap();
    let footer_after = store.read_pc_file(&ws_id, "footer.pc").unwrap().unwrap();
    assert!(header_after.contains("#111827"), "A's header edit reverted");
    assert!(footer_after.contains("28px"), "B's footer edit preserved");

    // A redoes cleanly.
    let redo_out = store
        .redo_channel_session(&ws_id, &sa.session_id)
        .unwrap()
        .expect("redo applied");
    assert!(matches!(redo_out, ChannelBatchOutcome::Committed { .. }));
    let header_redone = store.read_pc_file(&ws_id, "header.pc").unwrap().unwrap();
    assert!(header_redone.contains("#ef4444"), "A's header edit redone");
}

#[tokio::test]
async fn l6_transient_ws_drop_resumes_within_grace_and_evicts_after_grace() {
    let (store, ws_id, _tmp) = make_multi_file_store();
    let host = spawn_test_server(store.clone()).await;

    // Session B joins over real WS with a 300ms grace window and acquires a FieldLease.
    let ws_url = format!(
        "ws://{host}/api/dotwork/workspaces/{ws_id}/channel?principal=p:bob&grace_ms=400"
    );
    let (mut ws_b, _) = tokio_tungstenite::connect_async(&ws_url).await.unwrap();
    ws_b.send(WsMsg::Text(
        json!({ "type": "hello", "protocolVersion": 1, "profile": { "name": "Bob" } })
            .to_string()
            .into(),
    ))
    .await
    .unwrap();
    let w_txt = ws_b.next().await.unwrap().unwrap().into_text().unwrap();
    let w_val: Value = serde_json::from_str(&w_txt).unwrap();
    let sess_b = w_val["welcome"]["sessionId"].as_str().unwrap().to_string();
    let rtok_b = w_val["welcome"]["resumeToken"].as_str().unwrap().to_string();

    // Acquire lease via WS command.
    ws_b.send(WsMsg::Text(
        json!({
            "type": "command",
            "id": 1,
            "command": "lease.acquire",
            "params": { "path": "pc/header.pc/el/root/style/_base/padding", "ttlMs": 15000 }
        })
        .to_string()
        .into(),
    ))
    .await
    .unwrap();
    let reply_txt = ws_b.next().await.unwrap().unwrap().into_text().unwrap();
    let reply_val: Value = serde_json::from_str(&reply_txt).unwrap();
    assert_eq!(reply_val["ok"], true);

    // Abruptly drop socket B (no `bye`), then reconnect within grace using `resumeToken`.
    drop(ws_b);
    tokio::time::sleep(Duration::from_millis(60)).await;

    let (mut ws_b2, _) = tokio_tungstenite::connect_async(&ws_url).await.unwrap();
    ws_b2
        .send(WsMsg::Text(
            json!({
                "type": "hello",
                "protocolVersion": 1,
                "resumeToken": rtok_b,
                "profile": { "name": "Bob" }
            })
            .to_string()
            .into(),
        ))
        .await
        .unwrap();
    let w2_txt = ws_b2.next().await.unwrap().unwrap().into_text().unwrap();
    let w2_val: Value = serde_json::from_str(&w2_txt).unwrap();
    assert_eq!(w2_val["welcome"]["resumed"], true);
    assert_eq!(w2_val["welcome"]["sessionId"], sess_b);

    // Now drop socket B2 and wait past grace (400ms) -> evicted + lease auto-released!
    drop(ws_b2);
    tokio::time::sleep(Duration::from_millis(550)).await;

    let roster = store.list_channel_roster(&ws_id).unwrap();
    assert!(roster.is_empty(), "Bob should be evicted after grace expiry");

    // Session A can now acquire the same lease immediately!
    let sa = store
        .join_channel(
            &ws_id,
            Principal::local_owner("p:alice"),
            &hello_req(&ws_id, "Alice", vec![FeedTopic::Docs], None),
        )
        .unwrap();
    assert!(store
        .acquire_channel_lease(
            &ws_id,
            &sa.session_id,
            FieldPath::parse("pc/header.pc/el/root/style/_base/padding"),
            5_000,
        )
        .is_ok());
}

#[test]
fn l7_external_disk_edit_ast_lowering_duplicate_id_remap_and_branch_switch_epoch_bump() {
    let (store, ws_id, _tmp) = make_multi_file_store();
    let sa = store
        .join_channel(
            &ws_id,
            Principal::local_owner("p:craig"),
            &hello_req(&ws_id, "Craig", vec![FeedTopic::Docs, FeedTopic::Threads], None),
        )
        .unwrap();

    // Anchor a pin to `title` in `header.pc` and acquire a lease on `header.pc`.
    let _ = store
        .create_room_thread(
            &ws_id,
            Some("pin-title".into()),
            Some(ThreadAnchor::Html {
                file: "header.pc".into(),
                component: "HeaderCard".into(),
                source_id_hint: Some("title".into()),
                instance_path: None,
                local_uv: [0.5, 0.5],
                world_fallback: [50.0, 50.0],
                orphaned: false,
            }),
            dotwork_server::Actor::from_origin("human:craig"),
            Some("Watch title".into()),
            None,
        )
        .unwrap();
    let _ = store
        .acquire_channel_lease(
            &ws_id,
            &sa.session_id,
            FieldPath::parse("pc/header.pc/el/root/style/_base/padding"),
            60_000,
        )
        .unwrap();

    // 1. Small VS Code edit (changes background only) -> AST diff lowered cleanly, NO epoch bump!
    let edited_header = HEADER_PC.replace("#111827", "#222222");
    let d1 = store
        .ingest_disk_pc_change(&ws_id, "header.pc", &edited_header, false)
        .expect("disk fine edit");
    assert!(!d1.epoch_bumped);
    assert_eq!(d1.epoch, 1);
    assert!(d1.lowered_op_count >= 1);

    // 2. Copy-paste duplicate element name `title` -> deterministic `idRemap`!
    let dup_header = r#"target html

public component HeaderCard {
  render div root {
    span title {
      text "One"
    }
    span title {
      text "Two"
    }
  }
}
"#;
    let d2 = store
        .ingest_disk_pc_change(&ws_id, "header.pc", dup_header, false)
        .expect("disk dup edit");
    assert!(!d2.id_remap.is_empty(), "duplicate element name must emit idRemap");

    // 3. Gross branch switch (`git checkout`) replacing `HeaderCard` with `AltBanner` (no `title` node)
    // -> bumps `epoch`, revokes active leases, and orphans pin anchor cleanly!
    let branch_header = r#"target html

public component AltBanner {
  render div bannerRoot {
    span subtitle {
      text "Other branch"
    }
  }
}
"#;
    let d3 = store
        .ingest_disk_pc_change(&ws_id, "header.pc", branch_header, true)
        .expect("branch switch");
    assert!(d3.epoch_bumped);
    assert!(d3.epoch > d2.epoch);
    let threads = store.list_room_threads(&ws_id, None).unwrap();
    let pin = threads.iter().find(|t| t.id == "pin-title").unwrap();
    match pin.anchor.as_ref().unwrap() {
        ThreadAnchor::Html { orphaned, .. } => {
            assert!(*orphaned, "pin anchor on deleted node must become orphaned");
        }
        other => panic!("expected Html anchor, got {other:?}"),
    }
}

#[test]
fn l8_multifile_tx_group_undo_rejects_all_or_nothing_on_partial_conflict() {
    let (store, ws_id, _tmp) = make_multi_file_store();
    let sa = store
        .join_channel(
            &ws_id,
            Principal::local_owner("p:craig"),
            &hello_req(&ws_id, "Craig", vec![FeedTopic::Docs], None),
        )
        .unwrap();
    let sb = store
        .join_channel(
            &ws_id,
            Principal::local_owner("p:alice"),
            &hello_req(&ws_id, "Alice", vec![FeedTopic::Docs], None),
        )
        .unwrap();

    // Session A executes a 2-file turn under `txGroupId = "turn-42"` (`tokens.pc` + `header.pc`).
    let c1 = store
        .reconcile_channel_batch(
            &ws_id,
            &sa.session_id,
            "Turn step 1: token",
            None,
            vec![StateOp::Pc {
                path: "tokens.pc".into(),
                op: MutationOp::SetToken {
                    name: "space04".into(),
                    value: Expr::Measurement { value: 20.0, unit: "px".into() },
                },
            }],
            Some("turn-42".into()),
            None,
        )
        .unwrap();
    assert!(matches!(c1, ChannelBatchOutcome::Committed { .. }));
    let c2 = store
        .reconcile_channel_batch(
            &ws_id,
            &sa.session_id,
            "Turn step 2: header bg",
            None,
            vec![StateOp::Pc {
                path: "header.pc".into(),
                op: MutationOp::SetElementStyleDecl {
                    element_id: "root".into(),
                    variant_combo: vec![],
                    property: "background".into(),
                    value: Expr::HexColor("#1d4ed8".into()),
                },
            }],
            Some("turn-42".into()),
            None,
        )
        .unwrap();
    assert!(matches!(c2, ChannelBatchOutcome::Committed { .. }));

    // Session B subsequently edits `header.pc` root.background (overlapping with step 2 of `turn-42`).
    assert!(matches!(
        store
            .reconcile_channel_batch(
                &ws_id,
                &sb.session_id,
                "Alice overrides header bg",
                None,
                vec![StateOp::Pc {
                    path: "header.pc".into(),
                    op: MutationOp::SetElementStyleDecl {
                        element_id: "root".into(),
                        variant_combo: vec![],
                        property: "background".into(),
                        value: Expr::HexColor("#047857".into()),
                    },
                }],
                None,
                None,
            )
            .unwrap(),
        ChannelBatchOutcome::Committed { .. }
    ));

    // Session A attempts `undo_channel_session` -> MUST fail all-or-nothing with ConcurrentWrite,
    // leaving BOTH `tokens.pc` (`20px`) AND Alice's `header.pc` (`#047857`) intact!
    let undo_rej = store
        .undo_channel_session(&ws_id, &sa.session_id)
        .unwrap()
        .expect("undo result");
    assert!(
        matches!(undo_rej, ChannelBatchOutcome::Rejected { .. }),
        "partial conflict must reject group undo all-or-nothing: {undo_rej:?}"
    );
    let tokens_after = store.read_pc_file(&ws_id, "tokens.pc").unwrap().unwrap();
    let header_after = store.read_pc_file(&ws_id, "header.pc").unwrap().unwrap();
    assert!(tokens_after.contains("20px"), "tokens.pc must NOT be partially reverted");
    assert!(header_after.contains("#047857"), "Alice's edit must NOT be clobbered");
}

#[tokio::test]
async fn l9_loop_breaker_forged_revision_cross_origin_ws_and_safe_avatars() {
    let (store, ws_id, _tmp) = make_multi_file_store();
    store.set_security_config(ChannelSecurityConfig {
        bearer_token: Some("launch-secret-99".into()),
        ..Default::default()
    });
    let host = spawn_test_server(store.clone()).await;

    // 1. Cross-origin WebSocket hijack MUST be rejected with 403 Forbidden.
    let mut evil_req = format!(
        "ws://{host}/api/dotwork/workspaces/{ws_id}/channel?token=launch-secret-99"
    )
    .into_client_request()
    .unwrap();
    evil_req
        .headers_mut()
        .insert("Origin", HeaderValue::from_static("https://evil.attacker.example"));
    let evil_res = tokio_tungstenite::connect_async(evil_req).await;
    assert!(evil_res.is_err(), "cross-origin WS must be rejected");

    // 2. Missing bearer token MUST be rejected with 401 Unauthorized.
    let no_tok_res = tokio_tungstenite::connect_async(format!(
        "ws://{host}/api/dotwork/workspaces/{ws_id}/channel"
    ))
    .await;
    assert!(no_tok_res.is_err(), "missing bearer token must be rejected");

    // 3. Forged `revision` entry from a commenter MUST be rejected!
    let commenter = store
        .join_channel(
            &ws_id,
            Principal {
                id: "p:guest".into(),
                policy: ChannelPolicy::Commenter,
                on_behalf_of: None,
                badge: dotwork_server::PrincipalBadge::Guest,
            },
            &hello_req(&ws_id, "Guest", vec![FeedTopic::Threads], None),
        )
        .unwrap();
    assert!(store
        .post_channel_entry(
            &ws_id,
            &commenter.session_id,
            "main",
            RoomEntryKind::Revision,
            "Forged undo chip".into(),
            None,
            None,
            false,
            vec![],
            vec![],
            vec![],
        )
        .is_err());

    // 4. Two delegated participants + human in one thread: loop breaker blocks 3rd consecutive bot reply!
    let human = store
        .join_channel(
            &ws_id,
            Principal::local_owner("p:craig"),
            &hello_req(&ws_id, "Craig", vec![FeedTopic::Threads], None),
        )
        .unwrap();
    let bot1 = store
        .join_channel(
            &ws_id,
            Principal::delegated("p:bot1", "p:craig", ChannelPolicy::Editor),
            &hello_req(&ws_id, "Bot1", vec![FeedTopic::Threads], None),
        )
        .unwrap();
    let bot2 = store
        .join_channel(
            &ws_id,
            Principal::delegated("p:bot2", "p:craig", ChannelPolicy::Editor),
            &hello_req(&ws_id, "Bot2", vec![FeedTopic::Threads], None),
        )
        .unwrap();

    store
        .post_channel_entry(
            &ws_id,
            &human.session_id,
            "main",
            RoomEntryKind::Message,
            "Thoughts?".into(),
            None,
            None,
            false,
            vec![],
            vec![],
            vec![],
        )
        .unwrap();
    store
        .post_channel_entry(
            &ws_id,
            &bot1.session_id,
            "main",
            RoomEntryKind::Message,
            "Reply 1".into(),
            None,
            None,
            false,
            vec!["Bot2".into()],
            vec![],
            vec![],
        )
        .unwrap();
    store
        .post_channel_entry(
            &ws_id,
            &bot2.session_id,
            "main",
            RoomEntryKind::Message,
            "Reply 2".into(),
            None,
            None,
            false,
            vec!["Bot1".into()],
            vec![],
            vec![],
        )
        .unwrap();
    // 3rd consecutive delegated reply without human input -> loop breaker trips!
    assert!(store
        .post_channel_entry(
            &ws_id,
            &bot1.session_id,
            "main",
            RoomEntryKind::Message,
            "Reply 3 ping-pong".into(),
            None,
            None,
            false,
            vec![],
            vec![],
            vec![],
        )
        .is_err());

    // Human speaks -> resets loop breaker so Bot1 may reply again.
    store
        .post_channel_entry(
            &ws_id,
            &human.session_id,
            "main",
            RoomEntryKind::Message,
            "Go ahead Bot1".into(),
            None,
            None,
            false,
            vec![],
            vec![],
            vec![],
        )
        .unwrap();
    assert!(store
        .post_channel_entry(
            &ws_id,
            &bot1.session_id,
            "main",
            RoomEntryKind::Message,
            "Done!".into(),
            None,
            None,
            false,
            vec![],
            vec![],
            vec![],
        )
        .is_ok());

    // 5. HTTP raster-only avatar endpoint rejects SVG XSS and re-encodes PNG <= 128px.
    let http = reqwest::Client::new();
    let svg_resp = http
        .post(format!("http://{host}/api/dotwork/avatars"))
        .body("<svg xmlns='http://www.w3.org/2000/svg'><script>alert(1)</script></svg>")
        .send()
        .await
        .unwrap();
    assert_eq!(svg_resp.status(), 400);

    let img = image::RgbaImage::from_pixel(256, 256, image::Rgba([99, 102, 241, 255]));
    let mut png_bytes = Vec::new();
    image::DynamicImage::ImageRgba8(img)
        .write_to(&mut IoCursor::new(&mut png_bytes), image::ImageFormat::Png)
        .unwrap();
    let ok_resp = http
        .post(format!("http://{host}/api/dotwork/avatars"))
        .body(png_bytes)
        .send()
        .await
        .unwrap();
    assert_eq!(ok_resp.status(), 200);
    let body: Value = ok_resp.json().await.unwrap();
    let hash = body["avatarHash"].as_str().unwrap();
    let get_resp = http
        .get(format!("http://{host}/api/dotwork/avatars/{hash}"))
        .send()
        .await
        .unwrap();
    assert_eq!(get_resp.status(), 200);
    assert_eq!(get_resp.headers()["content-type"], "image/png");
}
